import { routeHead } from '../../../modules/dashboard/am-welcome/page-registry';
import {
    ITourCount,
    ITourFacts,
    ITourPath,
    ITourPerson,
    ITourPick,
    ITourSection,
    ITourState,
    ITourStep,
    ITourStepVariant,
    ITourWay,
    ITourWayPage,
    TTourFact,
} from './tour-types';

/** The sample table a step falls back to when the account has no table of its own. */
export const SAMPLE_TABLE: ITourPick = {
    instance: 'mongodb',
    database: 'shop',
    table: 'products',
};

/** The table of the tour data the steps use when the person has none of its own : a row of it points at nothing. */
export const TOUR_TABLE = 'customers';

/** The table of the tour data the steps about relations use : a customer, lines, products, one step away each. */
export const TOUR_RELATION_TABLE = 'orders';

/** The name of a table without the schema a database keeps it in : `public.orders` is `orders`. */
export function baseOf(table: string | undefined): string {
    return (table || '').split('.').pop() || '';
}

/** A table of the tour data by its name in the shop. */
export function tourTable(facts: ITourFacts | undefined, base: string): ITourPick | undefined {
    const found = (facts?.tables || []).find((table) => table.tour && baseOf(table.table) === base);
    return found
        ? {
            instance: found.instance,
            database: found.database,
            table: found.table,
        }
        : undefined;
}

/** The minutes a line of a step takes, read and done. */
const MINUTES_A_LINE = 1;

const count = (facts: ITourFacts | undefined, name: string): ITourCount => facts?.counts?.[name] || {
    own: 0,
    sample: 0,
};

/** Whether a fact holds. */
export function factHolds(fact: TTourFact, facts: ITourFacts | undefined): boolean {
    if (!facts) return false;
    const own = (name: string) => count(facts, name).own > 0;
    switch (fact) {
    case 'noSample':
        return facts.sampleItems === 0;
    case 'ownInstance':
        return (facts.instances || []).some((instance) => !instance.sample);
    case 'anyTable':
        return own('tables') || count(facts, 'tables').sample > 0;
    case 'apiPassword':
        return !!facts.apiPassword?.set;
    case 'ownCustomApi':
        return own('customApis');
    case 'ownHook':
        return own('hooks');
    case 'ownEvent':
        return own('events');
    case 'ownWebSocketEvent':
        return own('webSocketEvents');
    case 'anyScheduler':
        return own('schedulers');
    case 'ownUtilityClass':
        return own('utilityClasses');
    case 'secondGroup':
        return count(facts, 'groups').own > 1;
    case 'ownAuthProvider':
        return own('authProviders');
    case 'securityReport':
        return own('securityReports');
    case 'testCase':
        return own('testCases');
    case 'gitConnected':
        return !!facts.gitConnected;
    case 'developer':
        return own('developers');
    case 'website':
        return own('websites');
    case 'localClient':
        return !!facts.localClient;
    case 'tourData':
        return (facts.tourData || []).length > 0;
    default:
        return false;
    }
}

/** A number and a name in words : "1 table", "12 tables". */
function plural(amount: number, one: string, many = `${one}s`): string {
    return `${amount} ${amount === 1 ? one : many}`;
}

/** Why a step ticked itself, in one line : shown on the step. */
export function factSays(fact: TTourFact, facts: ITourFacts | undefined, pick?: ITourPick | null): string {
    if (!facts) return '';
    const own = (name: string) => count(facts, name).own;
    const table = pick?.table ? ` We use ${pick.table}.` : '';
    switch (fact) {
    case 'noSample':
        return 'No sample item is left on this account.';
    case 'ownInstance': {
        const mine = (facts.instances || []).filter((instance) => !instance.sample);
        return `You have ${plural(mine.length, 'database connection')}. We use ${mine[0]?.name}.`;
    }
    case 'anyTable':
        return `You have ${plural(own('tables') || count(facts, 'tables').sample, 'table')}.${table}`;
    case 'apiPassword':
        return `The API user default has a password. It is in your Default secret, at ${facts.apiPassword?.path}.`;
    case 'ownCustomApi':
        return `You have ${plural(own('customApis'), 'custom API')} of your own.`;
    case 'ownHook':
        return `You have ${plural(own('hooks'), 'hook')} of your own.`;
    case 'ownEvent':
        return `You have ${plural(own('events'), 'event')} of your own.`;
    case 'ownWebSocketEvent':
        return `You have ${plural(own('webSocketEvents'), 'WebSocket event')} of your own.`;
    case 'anyScheduler':
        return `You have ${plural(own('schedulers'), 'scheduler')}.`;
    case 'ownUtilityClass':
        return `You have ${plural(own('utilityClasses'), 'utility class', 'utility classes')} of your own.`;
    case 'secondGroup':
        return `You have ${plural(own('groups'), 'group')}.`;
    case 'ownAuthProvider':
        return `You have ${plural(own('authProviders'), 'auth provider')} of your own.`;
    case 'securityReport':
        return `You have ${plural(own('securityReports'), 'security report')}.`;
    case 'testCase':
        return `You have ${plural(own('testCases'), 'test case')}.`;
    case 'gitConnected':
        return 'A repository is connected.';
    case 'developer':
        return `You have ${plural(own('developers'), 'developer')}.`;
    case 'website':
        return `You have ${plural(own('websites'), 'website')}.`;
    case 'localClient':
        return 'A local client is connected.';
    case 'tourData': {
        const data = facts.tourData?.[0];
        return data ? `Tour data is on ${data.instance} : ${plural(data.tables.length, 'table')} in ${data.database}.` : '';
    }
    default:
        return '';
    }
}

/**
 * A step as this server shows it : a server Launchpad started has its own words for some steps, and an account with no
 * instance yet is told to make one.
 */
export function stepFor(step: ITourStep, facts: ITourFacts | undefined): ITourStep {
    const noInstance = !!facts && !(facts.instances || []).length;
    const variant: ITourStepVariant | undefined = facts?.launchpad ? step.onLaunchpad : noInstance ? step.noInstance : undefined;
    return variant
        ? {
            ...step,
            ...variant,
        }
        : step;
}

/** A step on its other way : the words, the page, the controls and the tick of that way, where it has its own. */
export function withInstead(step: ITourStep): ITourStep {
    if (!step.instead) return step;
    const { what, doIt, route, spots, tick } = step.instead;
    return {
        ...step,
        ...(what ? { what } : {}),
        ...(doIt ? { doIt } : {}),
        ...(route ? { route } : {}),
        ...(spots ? { spots } : {}),
        ...(tick ? { tick } : {}),
    };
}

/** A table as one word : `pg/app/public.orders`. */
export function tableKey(pick: ITourPick | undefined | null): string {
    return pick?.table ? `${pick.instance}/${pick.database}/${pick.table}` : '';
}

/** The tables of the person's own : neither sample nor tour data. */
export function ownTableKeys(facts: ITourFacts | undefined): string[] {
    return (facts?.tables || []).filter((table) => !table.sample && !table.tour).map((table) => tableKey(table));
}

/**
 * A table holds rows of the person : one of its own the tour did not make (`made` : the tables designed in the tour). Its
 * schema can have been read from it, or be there from before.
 */
export function holdsOwnRows(pick: ITourPick | undefined | null, facts: ITourFacts | undefined, made: string[]): boolean {
    const key = tableKey(pick);
    return !!key && ownTableKeys(facts).includes(key) && !made.includes(key);
}

/** The step opens on its other way : the way which only reads, on a table which holds rows of the person. */
export function opensInstead(step: ITourStep, pick: ITourPick | undefined | null, facts: ITourFacts | undefined, made: string[]): boolean {
    return !!step.instead?.ownRows && holdsOwnRows(pick, facts, made);
}

/**
 * Whether a person sees a step : it covers no page, or one of its pages is one this person sees. A step which installs a
 * version is not for a server in a container.
 */
export function stepShows(step: ITourStep, person: ITourPerson, pageLabels: string[]): boolean {
    if (step.selfUpdate && person.container) return false;
    const pages = (step.covers || []).filter((item) => pageLabels.includes(item));
    return !pages.length || pages.some((label) => person.pages.includes(label));
}

/**
 * The sections a person sees, with the steps it sees. The root user sees its own section alone, the others every
 * section but that one. A section with no step left is gone. `pageLabels` are the labels of every page of the registry,
 * so what a step covers beside pages (an item of the top bar) says nothing.
 */
export function sectionsFor(sections: ITourSection[], person: ITourPerson, pageLabels: string[]): ITourSection[] {
    return sections
        .filter((section) => !!section.root === person.root)
        .map((section) => ({
            ...section,
            // The section of the root user is written for it : its pages are not those of the registry.
            steps: section.root ? section.steps : section.steps.filter((step) => stepShows(step, person, pageLabels)),
        }))
        .filter((section) => section.steps.length > 0);
}

/** Every step of some sections, in their order. */
export function allSteps(sections: ITourSection[]): ITourStep[] {
    return sections.reduce((all, section) => all.concat(section.steps), <ITourStep[]>[]);
}

/** A step is out of the way : done, or skipped. A step started again (`OPEN`) is not. */
export function isSettled(step: ITourStep, state: ITourState | undefined): boolean {
    const mark = state?.steps?.[step.id];
    return mark === 'DONE' || mark === 'SKIPPED';
}

/** The person started the step again : what the account holds does not tick it back. */
export function isOpenAgain(step: ITourStep, state: ITourState | undefined): boolean {
    return state?.steps?.[step.id] === 'OPEN';
}

/**
 * The person started the step again, and what it waits for is there already : the person walks its lines and presses
 * Mark done. Else the step would tick the moment it starts, and show nothing. Do it again on a done step still ticks at
 * once, and says why.
 */
export function startsAgainHeld(step: ITourStep, facts: ITourFacts | undefined, state: ITourState | undefined): boolean {
    const fact = factOf(step);
    return !!fact && isOpenAgain(step, state) && factHolds(fact, facts);
}

/** How many steps of a list have a mark : what starting them again takes away. */
export function marksOf(steps: ITourStep[], state: ITourState | undefined): number {
    return steps.filter((step) => isSettled(step, state)).length;
}

export function isDone(step: ITourStep, state: ITourState | undefined): boolean {
    return state?.steps?.[step.id] === 'DONE';
}

/** How far a list of steps is : a skipped step counts as settled, so it never holds a section back. */
export function progressOf(steps: ITourStep[], state: ITourState | undefined): { done: number; total: number; percent: number } {
    const done = steps.filter((step) => isSettled(step, state)).length;
    return {
        done,
        total: steps.length,
        percent: steps.length ? Math.round((done / steps.length) * 100) : 0,
    };
}

/** The steps a list of ids names, in that order. */
export function stepsOfPath(path: ITourPath, sections: ITourSection[]): ITourStep[] {
    const steps = allSteps(sections);
    return path.steps.map((id) => steps.find((step) => step.id === id)).filter((step): step is ITourStep => !!step);
}

/** The step to go on with : the one the person left, else the first open one, of its path first. */
export function nextStep(sections: ITourSection[], state: ITourState | undefined, path?: ITourPath): ITourStep | undefined {
    const steps = allSteps(sections);
    const current = steps.find((step) => step.id === state?.current);
    if (current && !isSettled(current, state)) return current;
    const ofPath = path ? stepsOfPath(path, sections).find((step) => !isSettled(step, state)) : undefined;
    return ofPath || steps.find((step) => !isSettled(step, state));
}

/** The section a step is in. */
export function sectionOf(stepId: string | undefined | null, sections: ITourSection[]): ITourSection | undefined {
    return sections.find((section) => section.steps.some((step) => step.id === stepId));
}

/** The step after a step, in its section : none at the end of it. */
export function stepAfter(stepId: string, sections: ITourSection[]): ITourStep | undefined {
    const section = sectionOf(stepId, sections);
    if (!section) return undefined;
    return section.steps[section.steps.findIndex((step) => step.id === stepId) + 1];
}

/** The fact a step finishes by, when it has one. */
export function factOf(step: ITourStep): TTourFact | undefined {
    return step.tick?.kind === 'fact' || step.tick?.kind === 'call' ? step.tick.fact : undefined;
}

/**
 * The steps which ticked themselves by a fact of the account, and were not marked yet. A tick stays once earned. A step
 * the person started again is never earned : it ticks once the person does it.
 */
export function earnedByFacts(steps: ITourStep[], facts: ITourFacts | undefined, state: ITourState | undefined): ITourStep[] {
    // A table of the sample counts once the person chose to keep it : Clean start can still remove it.
    const cleanStart = state?.steps?.['clean-start'];
    const sampleCanGo = cleanStart !== 'DONE' && cleanStart !== 'SKIPPED' && !count(facts, 'tables').own;
    return steps.filter((step) => {
        const fact = factOf(step);
        if (fact === 'anyTable' && sampleCanGo) return false;
        const mark = state?.steps?.[step.id];
        return !!fact && mark !== 'DONE' && mark !== 'OPEN' && factHolds(fact, facts);
    });
}

/**
 * The table later steps use. What the person chose stays while it is there ; else the first own table ; else the table
 * of the tour data the steps write on ; else the sample table when it is there ; else none.
 */
export function pickOf(facts: ITourFacts | undefined, state: ITourState | undefined): ITourPick | undefined {
    const tables = facts?.tables || [];
    const chosen = state?.pick;
    if (chosen?.table && (!tables.length || tables.some((table) => table.table === chosen.table && table.instance === chosen.instance))) return chosen;
    const own = tables.find((table) => !table.sample && !table.tour);
    if (own) {
        return {
            instance: own.instance,
            database: own.database,
            table: own.table,
        };
    }
    const tour = tourTable(facts, TOUR_TABLE);
    if (tour) return tour;
    const sample = tables.find((table) => table.sample && table.table === SAMPLE_TABLE.table) || tables.find((table) => !table.tour) || tables[0];
    return sample
        ? {
            instance: sample.instance,
            database: sample.database,
            table: sample.table,
        }
        : undefined;
}

/** Whether a pick is a table of the sample data. */
export function isSamplePick(pick: ITourPick | undefined | null, facts: ITourFacts | undefined): boolean {
    if (!pick?.table) return false;
    return (facts?.tables || []).some((table) => table.sample && table.table === pick.table && table.instance === pick.instance);
}

/** Whether a pick is a table of the tour data : the tour made it, so a step may write on it. */
export function isTourPick(pick: ITourPick | undefined | null, facts: ITourFacts | undefined): boolean {
    if (!pick?.table) return false;
    return (facts?.tables || []).some((table) => table.tour && table.table === pick.table && table.instance === pick.instance);
}

/** A step which changes a table turns look-only on the person's own table : a tour never touches real data. */
export function isLookOnly(step: ITourStep, pick: ITourPick | undefined | null, facts: ITourFacts | undefined): boolean {
    return !!step.writes && !!pick?.table && !isSamplePick(pick, facts) && !isTourPick(pick, facts);
}

/** A text with the values of the pick in it. Without a pick the names stay out : "your table". */
export function withPick(text: string, pick: ITourPick | undefined | null): string {
    return text
        .replace(/\{\{table\}\}/g, pick?.table || 'your table')
        .replace(/\{\{database\}\}/g, pick?.database || 'your database')
        .replace(/\{\{instance\}\}/g, pick?.instance || 'your instance');
}

/** The address of a step, with the values of the pick. */
export function routeOf(step: ITourStep, pick: ITourPick | undefined | null, facts?: ITourFacts, user = ''): string | undefined {
    if (!step.route) return undefined;
    // Without a table the page opens as it is, and the coach leads from there.
    if (step.route.includes('{{') && !pick?.table) return step.route.split('?')[0];
    const instance = (facts?.instances || []).find((one) => one.name === pick?.instance);
    return step.route
        .replace(/\{\{table\}\}/g, encodeURIComponent(pick?.table || ''))
        .replace(/\{\{database\}\}/g, encodeURIComponent(pick?.database || ''))
        .replace(/\{\{instanceId\}\}/g, encodeURIComponent(instance?.id || ''))
        .replace(/\{\{user\}\}/g, encodeURIComponent(user))
        .replace(/\{\{instance\}\}/g, encodeURIComponent(pick?.instance || ''));
}

/** The URL is on the page of an address : the same page, whatever view of it or table is open. */
export function onPageOf(url: string | undefined, route: string | undefined): boolean {
    const head = routeHead(route || '');
    return !!head && routeHead(url || '') === head;
}

/** The word of the dashboard, first of every way. */
const DASHBOARD = 'Dashboard';
/** What the person clicks to reach the dashboard. */
const OPEN_DASHBOARD = 'Click the logo at the top left. It opens the Dashboard.';

/**
 * The way to the page of a step : the dashboard, then the box of the page on it. `pages` are the boxes of the dashboard
 * of this person, `home` the address of that dashboard. None when the page has no box : the tour opens it itself.
 */
export function wayOf(route: string | undefined, pages: ITourWayPage[], home: string): ITourWay | undefined {
    if (!route) return undefined;
    if (onPageOf(home, route)) {
        return {
            route,
            label: '',
            menu: '',
            box: '',
            crumbs: [DASHBOARD],
        };
    }
    const page = pages.find((one) => onPageOf(one.route, route));
    if (!page) return undefined;
    return {
        route,
        label: page.label,
        menu: page.menu,
        box: page.route,
        // The root user has a menu named Dashboard : it is said once.
        crumbs: [DASHBOARD, ...(page.menu && page.menu !== DASHBOARD ? [page.menu] : []), page.label],
    };
}

/** What the person does to get there, and the line they are at : on the dashboard, its box is next. */
export function wayLines(way: ITourWay, onHome: boolean): { lines: string[]; at: number } {
    if (!way.box) {
        return {
            lines: [OPEN_DASHBOARD],
            at: 0,
        };
    }
    return {
        lines: [OPEN_DASHBOARD, `Click ${way.label} on the Dashboard.`],
        at: onHome ? 1 : 0,
    };
}

/** A pattern of a call with the values of the pick, each read as it is. */
export function callPattern(pattern: string, pick: ITourPick | undefined | null): RegExp {
    const plain = (text: string | undefined) => (text || '').replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    return new RegExp(pattern
        .replace(/\{\{table\}\}/g, plain(pick?.table))
        .replace(/\{\{database\}\}/g, plain(pick?.database))
        .replace(/\{\{instance\}\}/g, plain(pick?.instance)));
}

/** A table with a relation for a step which needs one : the pick when it has one, else the orders of the tour data, else a sample table. */
export function tableWithRelation(pick: ITourPick | undefined | null, facts: ITourFacts | undefined): ITourPick | undefined {
    const tables = facts?.tables || [];
    const chosen = tables.find((table) => table.table === pick?.table && table.instance === pick?.instance);
    if (chosen?.relations) return pick || undefined;
    const tour = tourTable(facts, TOUR_RELATION_TABLE);
    if (tour) return tour;
    const sample = tables.find((table) => table.sample && table.relations);
    return sample
        ? {
            instance: sample.instance,
            database: sample.database,
            table: sample.table,
        }
        : undefined;
}

/** The minutes a step takes, as a person reads it : its lines, and one to read about it. */
export function minutesOf(step: ITourStep): number {
    return (step.doIt?.length || 0) * MINUTES_A_LINE + 1;
}

/** The minutes of what is left of some steps. */
export function minutesLeft(steps: ITourStep[], state: ITourState | undefined): number {
    return steps.filter((step) => !isSettled(step, state)).reduce((total, step) => total + minutesOf(step), 0);
}

/** Every word of a query is somewhere in a step. */
export function stepMatches(step: ITourStep, query: string): boolean {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return true;
    const hay = [step.title, step.what, ...(step.doIt || []), ...(step.covers || [])].join(' ').toLowerCase();
    return words.every((word) => hay.includes(word));
}

/** The steps a query finds, the ones it names in their title first. */
export function searchSteps(sections: ITourSection[], query: string): ITourStep[] {
    const needle = query.trim().toLowerCase();
    if (!needle) return [];
    const found = allSteps(sections).filter((step) => stepMatches(step, query));
    const inTitle = (step: ITourStep) => (step.title.toLowerCase().includes(needle) ? 0 : 1);
    return found.map((step, at) => ({
        step,
        at,
    })).sort((a, b) => inTitle(a.step) - inTitle(b.step) || a.at - b.at).map(({ step }) => step);
}

/** The steps about a page, by the label of the page. */
export function stepsOfPage(sections: ITourSection[], label: string | undefined): ITourStep[] {
    if (!label) return [];
    return allSteps(sections).filter((step) => (step.covers || []).includes(label));
}

/** A suggestion for the person, with why. */
export interface ITourSuggestion {
    /** The name of the suggestion : what closing it is saved by. */
    id: string;
    step: ITourStep;
    why: string;
}

/** The kinds of database tour data is made on, as people name them. */
export const TOUR_DATA_KINDS: Record<string, string> = {
    MONGO_DB: 'MongoDB',
    MYSQL_DB: 'MySQL',
    MARIA_DB: 'MariaDB',
    POSTGRE_SQL_DB: 'PostgreSQL',
};

/** The first instance of the person's own tour data can go on, when there is no tour data yet. */
export function instanceForTourData(facts: ITourFacts | undefined): { name: string; label: string } | undefined {
    if (!facts || (facts.tourData || []).length) return undefined;
    const own = (facts.instances || []).find((instance) => !instance.sample && TOUR_DATA_KINDS[instance.type]);
    return own
        ? {
            name: own.name,
            label: TOUR_DATA_KINDS[own.type],
        }
        : undefined;
}

/**
 * What this account would gain most from next, read from what it has : "You have 4 custom APIs and no test case". Only
 * what the person built counts, so the sample data suggests nothing. Later rules are for accounts which went further.
 * A suggestion the person closed is not shown again : the next one that holds shows.
 */
export function suggestion(sections: ITourSection[], facts: ITourFacts | undefined, state: ITourState | undefined): ITourSuggestion | undefined {
    if (!facts) return undefined;
    const steps = allSteps(sections);
    const own = (name: string) => count(facts, name).own;
    const open = (id: string) => {
        const step = steps.find((one) => one.id === id);
        return step && !isSettled(step, state) ? step : undefined;
    };
    // The first thing a database of the person's own wants : rows every step can show.
    const empty = instanceForTourData(facts);
    // [holds, name of the suggestion, step, why]
    const rules: [boolean, string, string, string][] = [
        [!!empty, 'tour-data', 'tour-data', `Your ${empty?.label} instance ${empty?.name} is connected, with no tour data yet.`],
        [own('customApis') > 0 && own('testCases') === 0, 'test-cases', 'test-cases', `You have ${plural(own('customApis'), 'custom API')} and no test case yet.`],
        [own('customApis') > 0 && own('securityReports') === 0, 'security-report-apis', 'security-report', `You have ${plural(own('customApis'), 'custom API')} and no security report yet.`],
        [own('tables') > 0 && own('securityReports') === 0, 'security-report-tables', 'security-report', `You have ${plural(own('tables'), 'table')} open to API calls. See who can reach them.`],
        [own('tables') > 0 && !facts.gitConnected, 'git', 'git', `You have ${plural(own('tables'), 'table')} and no repository yet.`],
        [own('customApis') > 1 && own('utilityClasses') === 0, 'shared-code', 'shared-code', `You have ${plural(own('customApis'), 'custom API')} with no shared code.`],
    ];
    for (const [holds, id, stepId, why] of rules) {
        const step = holds && !state?.dismissed?.[id] ? open(stepId) : undefined;
        if (step) {
            return {
                id,
                step,
                why,
            };
        }
    }
    return undefined;
}

/** The address of a video of the tour. Only the website knows where it is hosted. */
export function videoUrl(slug: string): string {
    return `https://apimaker.dev/videos/${slug}`;
}

/** The address of a page of the docs : `.html` before any `#`. */
export function docsUrl(path: string): string {
    const [page, part] = path.split('#');
    return `https://docs.apimaker.dev/${page}.html${part ? `#${part}` : ''}`;
}

/** A length of a video : "3:05". */
export function lengthOf(seconds: number | undefined): string {
    if (!seconds) return '';
    return `${Math.floor(seconds / 60)}:${String(Math.round(seconds % 60)).padStart(2, '0')}`;
}
