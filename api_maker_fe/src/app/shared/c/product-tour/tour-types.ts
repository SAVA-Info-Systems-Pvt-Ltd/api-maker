/**
 * The words of the product tour. Terms :
 *  - a step is one small task, a section a group of steps ;
 *  - the coach is the card docked at the bottom right while a step runs, a spot a control it marks on the page ;
 *  - a fact is something true of the account, the pick the table later steps use ;
 *  - a path is a short list of steps across the sections, for one goal.
 */

/** How a step finishes without a click on Mark done. */
export type TTourTick =
    | { kind: 'fact'; fact: TTourFact }
    /** The person reached a page : the start of its address. */
    | { kind: 'route'; route: string }
    /** A control appeared : its selector. */
    | { kind: 'seen'; seen: string }
    /**
     * A call of the panel matching a pattern succeeded, or the fact holds when one is named. `fromLine` : only a call made
     * from that line of `doIt` on counts, so a call of an earlier line (a save before the read) does not finish the step.
     */
    | { kind: 'call'; call: string; method?: string; fact?: TTourFact; fromLine?: number }
    | { kind: 'manual' };

/** The facts a step can wait for. */
export type TTourFact =
    | 'noSample'
    | 'ownInstance'
    | 'anyTable'
    | 'apiPassword'
    | 'ownCustomApi'
    | 'ownHook'
    | 'ownEvent'
    | 'ownWebSocketEvent'
    | 'anyScheduler'
    | 'ownUtilityClass'
    | 'secondGroup'
    | 'ownAuthProvider'
    | 'securityReport'
    | 'testCase'
    | 'gitConnected'
    | 'developer'
    | 'website'
    | 'localClient'
    | 'tourData';

/** A control a step marks. */
export interface ITourSpot {
    /** Selector of the control : `[data-tour="…"]` or `[data-test="…"]`. */
    at: string;
    /** What the coach says about it. */
    say?: string;
    /** The line of `doIt` it belongs to : the ring moves on when that line is done. */
    line?: number;
    /** What the person opens first when the control is not on screen. */
    open?: string;
    /**
     * The line moves on when a call of the panel matching this pattern works, not at the click : a failed save keeps the
     * person on it. Same values as the pattern of a tick (`{{table}}`…).
     */
    call?: string;
    /** The method of that call. */
    method?: string;
}

/** Another form of a step : on a server Launchpad started, on an account with no instance, or its other way. */
export interface ITourStepVariant {
    what?: string;
    doIt?: string[];
    route?: string;
    spots?: ITourSpot[];
    /** How this form finishes, when it is not as the step does. */
    tick?: TTourTick;
}

/**
 * Another way to do a step, offered on the coach : the person switches to it, and back. "Your database has tables
 * already? Give them a schema instead."
 */
export interface ITourInstead extends ITourStepVariant {
    /** What the coach offers on the first way, in one line. */
    offer: string;
    /** The button which takes this way. */
    button: string;
    /** What the coach says on this way, in one line, and the button back to the first one. */
    back: string;
    backButton: string;
    /**
     * Opens on this way when the table of the step holds rows of the person : a table of its own the tour did not make.
     * The sample, the tour data and a table designed in the tour take rows.
     */
    ownRows?: boolean;
}

/** One small task. */
export interface ITourStep {
    /** Never changes : progress is saved by it. */
    id: string;
    title: string;
    /** 2-3 lines, simple words. */
    what: string;
    /** What the person does, one short line each. */
    doIt: string[];
    /** The page it opens, with the values of the pick : `{{instance}}`, `{{database}}`, `{{table}}`. */
    route?: string;
    /** The controls it marks there. */
    spots?: ITourSpot[];
    /** How it finishes. Without it the person presses Mark done. */
    tick?: TTourTick;
    /** Changes a table : look-only on the person's own table. */
    writes?: boolean;
    /** The text shown instead on the person's own table. */
    lookOnly?: string;
    /** The step needs a relation : a table without one is offered the sample table, or look-only. */
    needsRelation?: boolean;
    /** Slugs of apimaker.dev/videos/<slug>. */
    videos?: string[];
    /** Paths of docs.apimaker.dev. */
    docs?: string[];
    /** Labels of the page registry and items of the top bar. */
    covers?: string[];
    /** Only where the engine installs its versions itself : a server in a container gets them with its image. */
    selfUpdate?: boolean;
    /** A card of its own in the coach. */
    card?: 'clean-start' | 'curl' | 'tour-data';
    /** The form on a server Launchpad started. */
    onLaunchpad?: ITourStepVariant;
    /** The form when the account has no instance at all : the person makes one first. Launchpad's form wins. */
    noInstance?: ITourStepVariant;
    /** Another way to do it, which the coach offers. */
    instead?: ITourInstead;
}

/** A group of steps. */
export interface ITourSection {
    id: string;
    title: string;
    /** One line under the title. */
    sub: string;
    /** Font Awesome class. */
    icon: string;
    steps: ITourStep[];
    /** One line of what the person now has. */
    finish?: string;
    /** Slug and docs path the finish card offers. */
    finishVideo?: string;
    finishDocs?: string;
    /** Only the root user sees it, and sees nothing else. */
    root?: boolean;
}

/** A short list of steps for one goal, across the sections. */
export interface ITourPath {
    id: string;
    title: string;
    sub: string;
    icon: string;
    steps: string[];
}

/** A box of the dashboard : a page the person opens from there, or from the menu of the same name at the top. */
export interface ITourWayPage {
    label: string;
    /** The column of the dashboard, and the menu of the top bar of the same name, the page is in (Development…). */
    menu: string;
    route: string;
}

/** The way to the page of a step : the tour shows it, the person clicks it. */
export interface ITourWay {
    /** The address of the step : where the person ends up. */
    route: string;
    /** The page, as its box names it. Empty when the page is the dashboard itself. */
    label: string;
    menu: string;
    /** The address of the box : its `data-tour-route`. Empty when the page is the dashboard itself. */
    box: string;
    /** Dashboard, the panel, the page. */
    crumbs: string[];
}

/** The table later steps use. */
export interface ITourPick {
    instance?: string;
    database?: string;
    table?: string;
}

/** How many of a kind an account has. */
export interface ITourCount {
    own: number;
    sample: number;
}

/** The password of the API user `default`, as the server sees it. The password itself never comes. */
export interface ITourApiPassword {
    user: boolean;
    path: string;
    set: boolean;
}

/** A table of the account with a schema, as the facts list it. */
export interface ITourTable {
    instance: string;
    database: string;
    table: string;
    sample: boolean;
    relations: boolean;
    /** A table of the tour data : the tour made it, to be written on. */
    tour?: boolean;
}

/** Tour data on the account : a database of an instance, with the tables the tour made there. */
export interface ITourDataFound {
    instance: string;
    type: string;
    /** The kind of database, as people name it : PostgreSQL. */
    label: string;
    database: string;
    tables: string[];
    /** The tour made the database : removing the tour data removes it too. */
    made: boolean;
}

/** What the server says is true of the account. */
export interface ITourFacts {
    launchpad: boolean;
    instances: { id: string; name: string; type: string; sample: boolean }[];
    tables: ITourTable[];
    counts: Record<string, ITourCount>;
    gitConnected: boolean;
    sampleItems: number;
    /** The API user `default` : whether it is there, the key of the Default secret its password is read from, and whether that key holds one. */
    apiPassword?: ITourApiPassword;
    /** The tour data of the account. */
    tourData?: ITourDataFound[];
    /** Said by the panel, not by the server : a local client is connected. */
    localClient?: boolean;
}

/** A table the tour data makes, as the card lists it. */
export interface ITourDataTable {
    /** As the APIs of the database name it : `public.orders`. */
    name: string;
    /** As the shop names it : `orders`. */
    base: string;
    about?: string;
    rows: number;
    relations?: boolean;
}

/** An instance tour data can be made on. */
export interface ITourDataInstance {
    name: string;
    type: string;
    label: string;
    sample: boolean;
    hasTourData: boolean;
}

/** What tour data would be on an instance (`tour-data`), and the tour data of the account. */
export interface ITourDataPlan {
    instances: ITourDataInstance[];
    found: ITourDataFound[];
    /** The instance this is about : none when the account has no instance tour data can go on. */
    instance: string | null;
    type?: string;
    label?: string;
    /** The database the tour makes when the person picks none. */
    database?: string;
    tables?: ITourDataTable[];
    rows: number;
    /** What is special on this kind of database. */
    notes?: string[];
    /** The server answers : else `problem` says why. */
    reachable?: boolean;
    problem?: string | null;
    /** A database of the name the tour makes is there already. */
    taken?: boolean;
    /** The databases the server has, for a person who may not make one. */
    databases?: string[] | null;
}

/** What the tour made (`add-tour-data`). */
export interface ITourDataAdded {
    instance: string;
    type: string;
    label: string;
    database: string;
    /** The tour made the database. */
    made: boolean;
    tables: ITourDataTable[];
    rows: number;
    /** The table the steps use, and the one the steps about relations use. */
    pick: ITourPick;
    relationPick: ITourPick;
    millis: number;
}

/** What the removal of tour data did (`remove-tour-data`). */
export interface ITourDataRemoved {
    removed: { instance: string; database: string; tables: number; databaseRemoved: boolean; why?: string }[];
    failed: { instance: string; database: string; why: string }[];
}

/**
 * The mark of a step. `OPEN` : the person started the step again. It counts as not done, and what the account holds
 * does not tick it back.
 */
export type TTourMark = 'DONE' | 'SKIPPED' | 'OPEN';

/** What a person keeps of the tour (`productTour` of the user). */
export interface ITourState {
    ask?: boolean;
    off?: boolean;
    steps?: { [stepId: string]: TTourMark };
    current?: string | null;
    goal?: string | null;
    pick?: ITourPick | null;
    percent?: number;
    /** The suggestions the person closed, by the name of each. */
    dismissed?: { [suggestionId: string]: boolean };
}

/** A sample item, as the clean start card lists it. */
export interface ITourSampleItem {
    model: string;
    kind: string;
    name: string;
    state: 'same' | 'changed' | 'kept';
    why?: string | null;
}

export interface ITourSampleList {
    items: ITourSampleItem[];
    same: number;
    changed: number;
    kept: number;
}

export interface ITourCleanStart {
    removed: ITourSampleItem[];
    kept: ITourSampleItem[];
    failed: ITourSampleItem[];
}

/** Who the tour is for : what decides the steps a person sees. */
export interface ITourPerson {
    root: boolean;
    /** Labels of the pages this person sees. */
    pages: string[];
    /** The server runs in a container of an image : no page installs a version there. */
    container?: boolean;
}

/** A control of a page guide. */
export interface ITourGuideItem {
    at: string;
    title: string;
    say: string;
}

/** The hand-written guide of a page. */
export interface ITourGuide {
    /** The label of the page in the registry. */
    page: string;
    /** The start of its address. */
    route: string;
    /** One line about the page. */
    about: string;
    items: ITourGuideItem[];
}
