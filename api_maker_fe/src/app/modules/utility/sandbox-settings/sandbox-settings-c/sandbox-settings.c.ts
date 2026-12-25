import { Component, ElementRef, OnDestroy, OnInit, ViewChild } from '@angular/core';
import * as _ from 'lodash';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { MonacoCS } from '../../../../../../common/app/services/monaco-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IAPIResponse } from '../../../../../assets/schema-types/types';
import { IUser, IUserSettings } from '../../../../interfaces/shared/models/IUser';
import {
    ESandboxFamily,
    FUNCTIONS_ENVIRONMENT,
    ISandboxBuild,
    ISandboxCapacity,
    ISandboxCatalog,
    ISandboxEnvironment,
    ISandboxEnvironments,
    ISandboxFamilyInfo,
    ISandboxFoundPackage,
    ISandboxFunctions,
    ISandboxOverview,
    ISandboxOverviewEnvironment,
    ISandboxPackage,
    ISandboxPermissionInfo,
    ISandboxPermissions,
    ISandboxRegistryInfo,
    ISandboxResources,
    ISandboxRunning,
    ISandboxRuntimeInfo,
    ISandboxRuntimeSettings,
    ISandboxServerSettings,
} from '../../../../interfaces/shared/models/ISandbox';
import { FilterMetadata } from 'primeng/api';
import { SandboxS } from '../../../../services/models/sandbox.s';
import { UserS } from '../../../../services/models/user.s';
import { AllowedOriginC } from '../allowed-origin-c/allowed-origin.c';
import { MOST_IDLE_MINUTES, MOST_SANDBOXES } from '../sandbox-capacity-c/sandbox-capacity.c';
import { functionsPayload } from '../edge-functions-c/edge-functions.c';
import { cleanPermissions } from '../sandbox-permissions';
import { cleanResources, effectiveOf, memoryText, processorsText, refusedResources, resourcesText } from '../sandbox-resources';
import { editor } from '../../../../../types/monaco/monaco';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { NavigationCS } from 'common/app/services/navigation-c.s';
import { EGitSyncType } from 'src/app/enums/shared/git/EGitSyncType';
import ICodeEditor = editor.ICodeEditor;
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/** How often the states of the images are asked while one is being built. */
const BUILD_POLL_MS = 4000;
/** How long the states are asked again after a save, whether an image is being built or not. */
const WATCH_AFTER_SAVE_MS = 20000;
/** How often what the sandboxes take is asked while the tab which shows it is looked at. */
const USE_POLL_MS = 10000;

/** What the page shows of the build of an image on one server. */
interface IBuildRow {
    serverId: string;
    serverName: string;
    isThisServer: boolean;
    build: ISandboxBuild;
}

/**
 * The state of an image on a server : not built yet (`none`) before its first build, and no code of its language yet
 * (`unneeded`) : an image is downloaded and built only for a language some code of the account is written in.
 */
type TImageState = 'failed' | 'building' | 'ready' | 'none' | 'unneeded';

/** A row of the table of the images : a runtime of a language on one server, its image there and its sandboxes there. */
interface IImageRow {
    /** The runtime and the server : `javascript:node@mac:48246`. */
    key: string;
    environment: ISandboxOverviewEnvironment;
    label: string;
    /** The runtime, for a language which has more than one. */
    runtimeLabel: string;
    /** What the filter of the runtimes looks in : the language and its runtime. */
    language: string;
    baseImage: string;
    serverId: string;
    serverName: string;
    isThisServer: boolean;
    /** The server said in the last seconds that it is there. */
    live: boolean;
    /** The last build of the image on the server : none before it is built there. */
    build: ISandboxBuild | null;
    state: TImageState;
    /** When the build ended, or began while it runs : 0 without a build. */
    at: number;
    /** Its sandboxes on the server : null when the server did not say them. */
    sandboxes: ISandboxRunning[] | null;
    /** Of all of them : their runners, the runs not over, the age of the oldest, the idle time of the last used. */
    runners: number;
    running: number;
    upSeconds: number;
    idleSeconds: number;
    /** What the fullest of them holds, of what it may : `312 MB of 1 GB`. Empty when the server did not say it. */
    memory: string;
    /** The processors all of them take now : null when the server did not say them. */
    processors: number | null;
}

/** A choice of a dropdown of the filters of the images. */
interface IFilterChoice {
    label: string;
    value: string;
}

/** A server the filter of the images offers. */
interface IServerChoice extends IFilterChoice {
    isThis: boolean;
    live: boolean;
}

/** The states the filter of the images offers. */
const IMAGE_STATES: IFilterChoice[] = [
    {
        label: 'Ready',
        value: 'ready',
    },
    {
        label: 'Building',
        value: 'building',
    },
    {
        label: 'Build failed',
        value: 'failed',
    },
    {
        label: 'Not built yet',
        value: 'none',
    },
    {
        label: 'No code yet',
        value: 'unneeded',
    },
];

/** A version the dropdown of a runtime offers. */
interface IVersionChoice {
    label: string;
    value: string;
}

/** No versions : one list for every package whose versions are not known, so a dropdown is not handed a new one at every look. */
const NO_VERSIONS: string[] = [];
/** No permissions : a server of before offers none. */
const NO_PERMISSIONS: ISandboxPermissionInfo[] = [];

/** A text and an editor to read it in : the final Dockerfile, the log of a build. */
interface IReader {
    title: string;
    note?: string;
    text: string;
    language: string;
}

/** A tab of the page : what the address says (`am_sandbox_tab`), its name, its icon, and its part of the documentation. */
export type TSandboxTab = 'languages' | 'functions' | 'resources' | 'images' | 'origins';

export interface ISandboxTab {
    key: TSandboxTab;
    label: string;
    icon: string;
    /** The anchor of its part of the page of the documentation. */
    docs: string;
}

/** The tabs, in their order : the runtime of the code and its packages first, the page opens on them. */
export const SANDBOX_TABS: ISandboxTab[] = [
    {
        key: 'languages',
        label: 'Runtime & packages',
        icon: 'fa-code',
        docs: 'languages',
    },
    {
        key: 'functions',
        label: 'Edge Functions',
        icon: 'fa-bolt',
        docs: 'edge-functions',
    },
    {
        key: 'resources',
        label: 'Resources',
        icon: 'fa-tachometer-alt',
        docs: 'resources',
    },
    {
        key: 'images',
        label: 'Images and sandboxes',
        icon: 'fa-network-wired',
        docs: 'images-and-sandboxes',
    },
    {
        key: 'origins',
        label: 'Allowed Origins',
        icon: 'fa-link',
        docs: 'allowed-origins',
    },
];

/** The tabs of an account whose Supabase project no server runs : it has no functions. */
const TABS_WITHOUT_FUNCTIONS = SANDBOX_TABS.filter(o => o.key !== 'functions');

/** The page of the documentation of Sandbox Settings : each tab has its part of it. */
const DOCS_PAGE = 'https://docs.apimaker.dev/v4/docs/settings/sandboxSettings.html';

/** What the Save of the page saves, in parts : the languages, the Edge Functions, what a sandbox may take, the sandboxes on
 * the servers. */
type TSavedPart = 'languages' | 'functions' | 'resources' | 'sandboxes';

/** The tab an address names : the languages unless it names another one. */
export function tabOf(named: string | null | undefined): TSandboxTab {
    return SANDBOX_TABS.find(o => o.key === named)?.key || 'languages';
}

@Component({
    selector: 'app-sandbox-settings-c',
    templateUrl: './sandbox-settings.c.html',
    styleUrls: ['./sandbox-settings.c.scss'],
})
export class SandboxSettingsC implements OnInit, OnDestroy {
    readonly EGitSyncType = EGitSyncType;
    /** The settings are part of the row of the user, so that row is what has the history. */
    adminUserId: string;

    loading = true;
    saving = false;
    loadError = '';

    catalog: ISandboxCatalog;
    overview: ISandboxOverview;
    /**
     * Every runtime of every language the servers told of, on each server which built its image or is there, in the
     * order of the languages : made again with each overview.
     */
    imageRows: IImageRow[] = [];
    /** The servers of the rows, for the filter : this one first, then the ones which are there. */
    imageServerChoices: IServerChoice[] = [];
    readonly imageStateChoices = IMAGE_STATES;
    /**
     * The filters of the table of the images, one for each column which has one : the table changes them in place, and
     * they stay while the overview is asked again. The server is the one which answered at first, until the person
     * chooses another one, or every server.
     */
    readonly imageFilters: { [field: string]: FilterMetadata } = {
        language: {
            value: null,
            matchMode: 'contains',
        },
        baseImage: {
            value: null,
            matchMode: 'contains',
        },
        serverId: {
            value: null,
            matchMode: 'equals',
        },
        state: {
            value: null,
            matchMode: 'equals',
        },
    };
    /** The filter of the server was given the server which answered. */
    private imageServerSet = false;
    /** The runtime code of each family runs on when it names none. */
    defaultRuntime: { [family: string]: string } = {};
    /**
     * What is set for the runtimes of each family which are not shown : `environments[family]` holds the version and
     * Dockerfile of the runtime which is shown, and the packages of the family.
     */
    private parked: { [family: string]: { [runtime: string]: ISandboxRuntimeSettings } } = {};
    settings: IUserSettings;

    /** What is being edited : the environment of each family. */
    environments: ISandboxEnvironments = {};
    /** How many sandboxes of each language, and how long an idle one stays : on every server, and on some servers of their own. */
    capacity: ISandboxCapacity = {
        sandboxCount: 0,
        idleMinutes: null,
        servers: [],
    };

    autoRestartSeconds: number = null;
    /** What a sandbox may take of its server : of every runtime, and of the ones which have some of their own. */
    resources: ISandboxResources = {};
    ownResources: { [runtime: string]: ISandboxResources | null } = {};
    /** What the Edge Functions of the Supabase project of the account run in, and what they may do. */
    functions: ISandboxFunctions = {};
    functionsPermissions: ISandboxPermissions = {};
    /** What was saved last, to tell what changed : the languages, the Edge Functions, the sandboxes on the servers. */
    private saved: { [part in TSavedPart]: string } = {
        languages: '',
        functions: '',
        resources: '',
        sandboxes: '',
    };

    /** The tab shown : every tab stays made while another one is shown, so nothing it holds is lost. */
    tab: TSandboxTab = 'languages';

    /** The allowed origins, as their grid shows them. */
    originRows: { name: string }[] = [];

    selected: ESandboxFamily = 'javascript';
    /** The families whose Dockerfile is the account's own. */
    customDockerfile: { [family: string]: boolean } = {};

    /** The versions of each runtime its image has, newest first : the suggested ones until Docker Hub answered. */
    runtimeVersions: { [runtime: string]: string[] } = {};
    /** What the dropdown of the version was made of last, and what it offers : made again only when one of these changed. */
    private choicesOf: { runtime: string; offered: string[]; current: string; choices: IVersionChoice[] } = {
        runtime: '',
        offered: null,
        current: '',
        choices: [],
    };
    /** The versions of each package, by registry and name. */
    packageVersions: { [key: string]: string[] } = {};

    search = {
        text: '',
        found: <ISandboxFoundPackage[]>[],
        loading: false,
        open: false,
        error: '',
    };

    newPackage = {
        name: '',
        version: '',
    };

    private searchTimer: any;
    private searchAsked = 0;

    reader: IReader = null;
    readerOptions: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: 'dockerfile',
        contextmenu: true,
        minimap: { enabled: false },
    };

    private readerEditor: MonacoEditorProxy;

    dockerEditor: MonacoEditorProxy;
    dockerOptions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'dockerfile',
        contextmenu: true,
        minimap: { enabled: false },
    };

    private pollTimer: any;
    /** Until when the states are asked again after a save, building or not (see pollWhileBuilding). */
    private watchUntil = 0;

    @ViewChild('allowedOriginC') allowedOriginC: AllowedOriginC;
    @ViewChild('page', { static: true }) pageRef: ElementRef<HTMLElement>;
    @ViewChild('bar', { static: true }) barRef: ElementRef<HTMLElement>;

    /** Follows the height of the bar, which wraps on a narrow window : the list of the languages stays below it. */
    private barWatch: ResizeObserver;

    constructor(
        private authCS: AuthCS<IUser>,
        private userS: UserS,
        private sandboxS: SandboxS,
        private notificationS: NotificationCS,
        private monacoS: MonacoCS,
        private generalCS: GeneralCS,
        private navigationCS?: NavigationCS,
    ) {
    }

    async ngOnInit() {
        this.adminUserId = this.authCS.getUserId();
        this.generalCS.setNewTitle('Sandbox Settings');
        // A link can open another tab : `?am_sandbox_tab=origins`.
        this.tab = tabOf(this.navigationCS?.getQueryParam(EQueryParam.am_sandbox_tab));
        this.watchBar();
        await this.load();
    }

    /** The height of the bar, as a variable of the page its sticky parts read (`--sb-bar-height`). */
    private watchBar() {
        const page = this.pageRef?.nativeElement;
        const bar = this.barRef?.nativeElement;
        if (!page || !bar || typeof ResizeObserver === 'undefined') return;
        this.barWatch = new ResizeObserver(() => page.style.setProperty('--sb-bar-height', `${Math.round(bar.offsetHeight)}px`));
        this.barWatch.observe(bar);
    }

    // ───────────────────────────────── the tabs ─────────────────────────────────

    /** The tabs of the page : the one of the Edge Functions when the account has some. */
    get tabs(): ISandboxTab[] {
        return this.hasFunctions ? SANDBOX_TABS : TABS_WITHOUT_FUNCTIONS;
    }

    /** Whether the page shows the Edge Functions : a server runs the Supabase project of the account, or their settings
     * were saved while one did. */
    get hasFunctions(): boolean {
        return !!this.overview?.edgeFunctions || !!Object.keys(this.settings?.sandbox?.edgeFunctions || {}).length;
    }

    /** Another tab is shown, and the address says it in place : a reload, or a link copied, opens it again ; Back
     * leaves the page, as it did before the tabs. */
    chooseTab(tab: TSandboxTab) {
        if (tab === this.tab) return;
        this.syncDockerfile();
        this.tab = tab;
        // What the sandboxes take is shown as it is now, not as it was when the page opened.
        if (tab === 'resources' && this.overview) this.loadOverview();
        this.navigationCS?.setQueryParams({ [EQueryParam.am_sandbox_tab]: tab === 'languages' ? null : tab }, true).then();
    }

    /** The part of the documentation of the tab shown. */
    get docsUrl(): string {
        return `${DOCS_PAGE}#${this.tabs.find(o => o.key === this.tab)?.docs || 'languages'}`;
    }

    /** Whether a tab holds changes which are not saved : the languages, the Edge Functions, what a sandbox may take, or the
     * sandboxes on the servers. The allowed origins are saved as soon as they change. */
    dirtyTab(tab: TSandboxTab): boolean {
        const part: TSavedPart = tab === 'images' ? 'sandboxes' : tab === 'languages' || tab === 'functions' || tab === 'resources' ? tab : null;
        return !!part && !this.loading && !!this.catalog && this.snapshotOf(part) !== this.saved[part];
    }

    /** How the images of every language stand on the servers, for the mark of their tab : a build failed somewhere,
     * one runs, or nothing to say. */
    get imagesState(): 'failed' | 'building' | '' {
        if (this.imageRows.some(o => o.state === 'failed')) return 'failed';
        if (this.imageRows.some(o => o.state === 'building')) return 'building';
        return '';
    }

    /** How many origins are allowed : with one, every other origin is refused. */
    get originCount(): number {
        return this.allowedOrigins().length;
    }

    // ───────────────────────────────── loading ─────────────────────────────────

    async load() {
        this.loading = true;
        this.loadError = '';
        try {
            const [catalog, settings] = await Promise.all([
                this.sandboxS.catalog(),
                this.userS.getAdminSettings<IUserSettings>(this.adminUserId).toPromise(),
            ]);
            this.catalog = catalog.data;
            this.settings = settings.data || <IUserSettings>{};
            this.takeSettings(this.settings);
            if (!this.familyInfo(this.selected)) this.selected = this.catalog.families[0]?.family;
            // The versions of the runtime which is shown : its dropdown offers the ones of Docker Hub from the start.
            this.loadRuntimeVersions(this.runtime?.name);
            await this.loadOverview();
            // An address which names the tab of the functions, of an account without any.
            if (!this.tabs.some(o => o.key === this.tab)) this.tab = 'languages';
        } catch (e) {
            this.loadError = e?.error?.errors?.[0]?.message || e?.message || 'The settings of the sandboxes could not be read.';
        } finally {
            this.loading = false;
        }
    }

    /** The settings as the page edits them : an environment for every family the server runs. */
    private takeSettings(settings: IUserSettings) {
        const sandbox = settings.sandbox || <any>{};
        this.capacity = this.capacityOf(sandbox);
        this.autoRestartSeconds = sandbox.automaticSandboxRestartInSeconds || null;
        this.resources = { ...(sandbox.resources || {}) };
        this.ownResources = {};
        const stored: ISandboxEnvironments = sandbox.environments || {};
        this.environments = {};
        this.customDockerfile = {};
        for (const family of this.catalog.families) {
            const environment = _.cloneDeep(stored[family.family]) || <ISandboxEnvironment>{};
            const runtime = family.runtimes.some(o => o.name === environment.runtime) ? environment.runtime : family.defaultRuntime;
            this.defaultRuntime[family.family] = runtime;
            const parked: { [name: string]: ISandboxRuntimeSettings } = {};
            for (const info of family.runtimes) {
                const own = environment.runtimes?.[info.name];
                if (own) parked[info.name] = this.runtimeSettings(own);
                const resources = cleanResources((own || (info.name === runtime ? environment : null))?.resources);
                if (resources) this.ownResources[info.name] = resources;
            }
            // The runtime the family runs on is shown first : settings of its own win over the ones of the family.
            const shown = parked[runtime] || this.runtimeSettings(environment);
            delete parked[runtime];
            this.parked[family.family] = parked;
            this.environments[family.family] = {
                runtime,
                version: shown.version,
                packages: (environment.packages || []).map(o => ({
                    name: o.name,
                    version: o.version || '',
                    active: o.active !== false,
                })),
                dockerfile: shown.dockerfile,
                permissions: shown.permissions,
            };
            this.customDockerfile[family.family] = !!shown.dockerfile;
        }
        this.functions = _.cloneDeep(sandbox.edgeFunctions) || {};
        this.functionsPermissions = this.functions.permissions || {};
        this.originRows = [...(settings.allowedOrigins || [])].sort().map(name => ({ name }));
        this.saved = {
            languages: this.snapshotOf('languages'),
            functions: this.snapshotOf('functions'),
            resources: this.snapshotOf('resources'),
            sandboxes: this.snapshotOf('sandboxes'),
        };
    }

    /**
     * How many sandboxes, and how long an idle one stays, as the page edits them : the count of every server (0 : from
     * the cores of each server), the idle minutes of every server (null : the default of each server, 0 : never), and
     * the servers with settings of their own.
     */
    private capacityOf(sandbox: Partial<IUserSettings['sandbox']>): ISandboxCapacity {
        const number = (value: any): number | null => (typeof value === 'number' && isFinite(value) && value >= 0 ? value : null);
        return {
            sandboxCount: number(sandbox.sandboxCount) ?? 0,
            idleMinutes: number(sandbox.removeSandboxInactiveSinceMinutes),
            servers: (sandbox.servers || []).filter(o => o && o.server).map(o => ({
                server: o.server,
                name: o.name || '',
                sandboxCount: number(o.sandboxCount),
                removeSandboxInactiveSinceMinutes: number(o.removeSandboxInactiveSinceMinutes),
            })),
        };
    }

    /** The servers with settings of their own as they are saved. */
    private serversPayload(): ISandboxServerSettings[] {
        return (this.capacity.servers || []).map(o => ({
            server: o.server,
            name: o.name || '',
            sandboxCount: o.sandboxCount ?? null,
            removeSandboxInactiveSinceMinutes: o.removeSandboxInactiveSinceMinutes ?? null,
        }));
    }

    /** Why how many sandboxes, or how long an idle one stays, can not be saved. Nothing when they can. */
    private capacityRefusal(): string {
        const isCount = (count: number) => Number.isInteger(count) && count >= 0 && count <= MOST_SANDBOXES;
        const isMinutes = (minutes: number) => minutes == null || (isFinite(minutes) && minutes >= 0 && minutes <= MOST_IDLE_MINUTES);
        if (!isCount(this.capacity.sandboxCount)) return `The sandboxes are 0 (auto) to ${MOST_SANDBOXES}.`;
        if (!isMinutes(this.capacity.idleMinutes)) return `Idle sandboxes are removed after 0 (never) to ${MOST_IDLE_MINUTES} minutes.`;
        for (const own of this.capacity.servers || []) {
            const name = own.name || own.server;
            if (own.sandboxCount != null && !isCount(own.sandboxCount)) return `${name} : its sandboxes are 0 (auto) to ${MOST_SANDBOXES}.`;
            if (!isMinutes(own.removeSandboxInactiveSinceMinutes)) return `${name} : idle sandboxes are removed after 0 (never) to ${MOST_IDLE_MINUTES} minutes.`;
        }
        return '';
    }

    /** Why what a sandbox may take can not be saved : of every runtime, or of one. Nothing when it can. */
    private resourcesRefusal(): string {
        const refused = refusedResources(this.resources);
        if (refused) return refused;
        for (const family of this.catalog.families) {
            for (const runtime of family.runtimes) {
                const own = refusedResources(this.ownResources[runtime.name], runtime.label, runtime.needs);
                if (own) return own;
            }
        }
        return '';
    }

    /** What a sandbox of the runtime which is shown may take, in a few words : for the tab of the runtimes. */
    get shownResources(): string {
        const runtime = this.runtime;
        return runtime ? resourcesText(effectiveOf(this.resources, this.ownResources[runtime.name], runtime.needs)) : '';
    }

    /** What is set for a runtime, as the page edits it. */
    private runtimeSettings(of: Partial<ISandboxRuntimeSettings>): ISandboxRuntimeSettings {
        return {
            version: of?.version || '',
            dockerfile: of?.dockerfile || '',
            permissions: { ...(of?.permissions || {}) },
        };
    }

    /** Whether the runtime which is shown is the one code of the family runs on when it names none. */
    get isDefaultRuntime(): boolean {
        return !!this.environment && this.defaultRuntime[this.selected] === this.environment.runtime;
    }

    /** What a person calls the runtime code of the family runs on by default. */
    get defaultRuntimeLabel(): string {
        return this.family?.runtimes.find(o => o.name === this.defaultRuntime[this.selected])?.label || '';
    }

    /** Code of the family which names no runtime runs on the runtime which is shown. */
    makeDefaultRuntime() {
        if (this.environment) this.defaultRuntime[this.selected] = this.environment.runtime;
    }

    async loadOverview() {
        try {
            this.overview = (await this.sandboxS.overview()).data;
        } catch (e) {
            // The states of the images are a help : the settings are edited without them.
            this.overview = null;
        }
        this.imageRows = this.imageRowsOf(this.overview);
        // The same list while the servers are the same : a dropdown handed a new list while it is open closes.
        const choices = this.serverChoicesOf(this.imageRows);
        if (JSON.stringify(choices) !== JSON.stringify(this.imageServerChoices)) this.imageServerChoices = choices;
        // The table shows the server which answered at first : the person chooses another one, or every server. The table
        // filters its new rows with it ; a server which has no row any more gives way to every server.
        const filter = this.imageFilters.serverId;
        if (!this.imageServerSet && this.overview?.server) {
            filter.value = this.overview.server;
            this.imageServerSet = true;
        } else if (this.overview && filter.value && !choices.some(o => o.value === filter.value)) {
            filter.value = null;
        }
        this.pollWhileBuilding();
    }

    /**
     * The states are asked again while an image is being built somewhere, and for a while after a save : the servers
     * start their builds when they hear of the save, which can be after the first look of the page (it then showed the
     * image before the save, and never the build). Now and then too while the tab Resources is looked at : it shows what the
     * sandboxes take now.
     */
    private pollWhileBuilding() {
        clearTimeout(this.pollTimer);
        const building = (this.overview?.environments || []).some(environment =>
            Object.values(environment.builds || {}).some(build => build.state === 'building'),
        );
        if (building || Date.now() < this.watchUntil) this.pollTimer = setTimeout(() => this.loadOverview(), BUILD_POLL_MS);
        else if (this.tab === 'resources') this.pollTimer = setTimeout(() => this.lookAtUse(), USE_POLL_MS);
    }

    /** Asks what the sandboxes take, unless nobody looks at it : then it is asked at the next moment somebody does. */
    private lookAtUse() {
        if (this.tab !== 'resources') return;
        if (typeof document !== 'undefined' && document.visibilityState === 'hidden') this.pollTimer = setTimeout(() => this.lookAtUse(), USE_POLL_MS);
        else this.loadOverview();
    }

    /** The states are asked again for a while : the servers start their builds, or their sandboxes, in a moment. */
    private watchForAWhile() {
        this.watchUntil = Date.now() + WATCH_AFTER_SAVE_MS;
    }

    // ───────────────────────────────── what is shown ─────────────────────────────────

    familyInfo(family: ESandboxFamily): ISandboxFamilyInfo {
        return this.catalog?.families.find(o => o.family === family);
    }

    get family(): ISandboxFamilyInfo {
        return this.familyInfo(this.selected);
    }

    get environment(): ISandboxEnvironment {
        return this.environments[this.selected];
    }

    runtimeOf(family: ESandboxFamily): ISandboxRuntimeInfo {
        const info = this.familyInfo(family);
        const name = this.environments[family]?.runtime;
        return info?.runtimes.find(o => o.name === name) || info?.runtimes[0];
    }

    get runtime(): ISandboxRuntimeInfo {
        return this.runtimeOf(this.selected);
    }

    get registry(): ISandboxRegistryInfo {
        return this.catalog?.registries.find(o => o.name === this.runtime?.registry);
    }

    /**
     * The versions the dropdown of the runtime which is shown offers : the ones the backend lists (none older than
     * the oldest version API Maker runs the runtime in). A version which was saved and is not listed any more is
     * shown too, said so : it can be changed, and is refused when it is saved as it is.
     */
    get versionChoices(): IVersionChoice[] {
        const runtime = this.runtime;
        if (!runtime) return this.choicesOf.choices;
        const offered = this.runtimeVersions[runtime.name] || runtime.versions || NO_VERSIONS;
        const current = (this.environment?.version || '').trim();
        const kept = this.choicesOf;
        if (kept.runtime === runtime.name && kept.offered === offered && kept.current === current) return kept.choices;
        const choices: IVersionChoice[] = offered.map(version => ({
            label: version,
            value: version,
        }));
        if (current && !offered.includes(current)) {
            choices.unshift({
                label: `${current}  (not offered)`,
                value: current,
            });
        }
        this.choicesOf = {
            runtime: runtime.name,
            offered,
            current,
            choices,
        };
        return choices;
    }

    /** The image the environment of a family is built from : `node:24-slim`. */
    baseImage(family: ESandboxFamily): string {
        const runtime = this.runtimeOf(family);
        if (!runtime) return '';
        const version = (this.environments[family]?.version || '').trim() || runtime.defaultVersion;
        return runtime.image.replace('{version}', version);
    }

    /** The state of the images and sandboxes of a family : of the runtime which is shown, else of the first of its runtimes. */
    overviewOf(family: ESandboxFamily): ISandboxOverviewEnvironment {
        const ofFamily = (this.overview?.environments || []).filter(o => o.family === family && !this.isOfFunctions(o));
        const shown = this.environments[family]?.runtime;
        // Before the settings are saved the server knows the runtime the family ran on : it is shown for the list of languages.
        return ofFamily.find(o => o.runtime === shown) || (family === this.selected ? undefined : ofFamily[0]) || ofFamily.find(o => !shown);
    }

    /** Whether an environment is the one of the Edge Functions : a sandbox of their own, beside the one of the code. */
    isOfFunctions(environment: ISandboxOverviewEnvironment): boolean {
        return environment.key === FUNCTIONS_ENVIRONMENT;
    }

    /** The image of Deno, as the settings which are edited have it : the Edge Functions run in it too. */
    get denoImage(): string {
        const deno = this.familyInfo('javascript')?.runtimes.find(o => o.name === 'deno');
        if (!deno) return '';
        const environment = this.environments.javascript;
        const version = environment?.runtime === 'deno' ? environment.version : this.parked.javascript?.deno?.version;
        return deno.image.replace('{version}', (version || '').trim() || deno.defaultVersion);
    }

    /** The settings of Deno are shown : its version and its Dockerfile are the ones of the Edge Functions too. */
    showDeno() {
        this.chooseTab('languages');
        const deno = this.familyInfo('javascript')?.runtimes.find(o => o.name === 'deno');
        if (deno) this.chooseRuntime(deno);
    }

    /** The states of the image of a family on every server, this server first. */
    buildsOf(family: ESandboxFamily): IBuildRow[] {
        return this.buildRowsOf(this.overviewOf(family));
    }

    /** The states of the image of a runtime of a language on every server, this server first. */
    private buildRowsOf(environment: ISandboxOverviewEnvironment): IBuildRow[] {
        const builds = environment?.builds || {};
        return Object.keys(builds)
            .map(serverId => ({
                serverId,
                serverName: this.overview?.servers?.[serverId]?.name || serverId,
                isThisServer: serverId === this.overview?.server,
                build: builds[serverId],
            }))
            .sort((a, b) => Number(b.isThisServer) - Number(a.isThisServer) || a.serverName.localeCompare(b.serverName));
    }

    /**
     * The rows of the table of the images : each runtime of each language on each server which built its image, and on
     * each server which is there (it builds the image when the code first runs). Language after language, as the
     * servers list them ; on each, this server first, then the ones which are there, then the others by name. The
     * runtime is named when the language has more than one.
     */
    private imageRowsOf(overview: ISandboxOverview): IImageRow[] {
        const servers = overview?.servers || {};
        const here = overview?.server || '';
        const isLive = (id: string) => id === here || !!servers[id]?.live;
        const nameOf = (id: string) => servers[id]?.name || id;
        const rows: IImageRow[] = [];
        for (const environment of overview?.environments || []) {
            const family = this.familyInfo(environment.family);
            const runtime = family?.runtimes.find(o => o.name === environment.runtime);
            const ofFunctions = this.isOfFunctions(environment);
            const label = ofFunctions ? 'Edge Functions' : family?.label || environment.family;
            const runtimeLabel = family?.runtimes.length > 1 ? runtime?.label || environment.runtime : '';
            const builds = environment.builds || {};
            const ids = [...new Set([...Object.keys(builds), ...Object.keys(servers).filter(isLive), ...(here ? [here] : [])])];
            ids.sort((a, b) => Number(b === here) - Number(a === here) || Number(isLive(b)) - Number(isLive(a)) || nameOf(a).localeCompare(nameOf(b)) || a.localeCompare(b));
            for (const serverId of ids) {
                const build = builds[serverId] || null;
                const sandboxes = this.sandboxesOf(environment, serverId, here);
                rows.push({
                    key: `${ofFunctions ? FUNCTIONS_ENVIRONMENT : `${environment.family}:${environment.runtime}`}@${serverId}`,
                    environment,
                    label,
                    runtimeLabel,
                    language: `${label} ${runtimeLabel}`.trim(),
                    baseImage: environment.baseImage || '',
                    serverId,
                    serverName: nameOf(serverId),
                    isThisServer: serverId === here,
                    live: isLive(serverId),
                    build,
                    // A server of before which does not say whether code needs the image : not built yet.
                    state: build?.state || (environment.needed === false ? 'unneeded' : 'none'),
                    at: (build?.state === 'building' ? build.startedAt : build?.finishedAt) || 0,
                    sandboxes,
                    runners: (sandboxes || []).reduce((sum, o) => sum + (o.runners || 0), 0),
                    running: (sandboxes || []).reduce((sum, o) => sum + (o.running || 0), 0),
                    upSeconds: Math.max(0, ...(sandboxes || []).map(o => o.ageSeconds || 0)),
                    idleSeconds: sandboxes?.length ? Math.min(...sandboxes.map(o => o.idleSeconds || 0)) : 0,
                    ...this.takenOf(sandboxes || []),
                });
            }
        }
        return rows;
    }

    /** What the sandboxes of a row take : the memory of the fullest one, the processors of all of them. */
    private takenOf(sandboxes: ISandboxRunning[]): Pick<IImageRow, 'memory' | 'processors'> {
        const share = (o: ISandboxRunning) => (o.taken?.memoryMb || 0) / (o.resources?.memoryMb || Infinity);
        const fullest = [...sandboxes].sort((a, b) => share(b) - share(a) || (b.taken?.memoryMb || 0) - (a.taken?.memoryMb || 0))[0];
        const said = sandboxes.filter(o => o.taken?.processors !== undefined);
        return {
            memory: memoryText(fullest?.taken, fullest?.resources),
            processors: said.length ? Number(said.reduce((sum, o) => sum + o.taken.processors, 0).toFixed(2)) : null,
        };
    }

    /**
     * The sandboxes of a runtime on a server : null when that server did not say them. A server which answers alone
     * for its sandboxes (API Maker before `sandboxesOn`) says the ones of the server which answered only.
     */
    private sandboxesOf(environment: ISandboxOverviewEnvironment, serverId: string, here: string): ISandboxRunning[] | null {
        if (environment.sandboxesOn) return environment.sandboxesOn[serverId] || null;
        return serverId === here ? environment.sandboxes || [] : null;
    }

    /** The servers of the rows, as the filter of the images offers them, in the order of the rows. */
    private serverChoicesOf(rows: IImageRow[]): IServerChoice[] {
        const choices: IServerChoice[] = [];
        for (const row of [...rows].sort((a, b) => Number(b.isThisServer) - Number(a.isThisServer) || Number(b.live) - Number(a.live) || a.serverName.localeCompare(b.serverName))) {
            if (choices.some(o => o.value === row.serverId)) continue;
            choices.push({
                label: row.serverName,
                value: row.serverId,
                isThis: row.isThisServer,
                live: row.live,
            });
        }
        return choices;
    }

    /** The permissions the backend offers for the Edge Functions : the ones of Deno. */
    get functionsPermissionsOffered(): ISandboxPermissionInfo[] {
        return this.familyInfo('javascript')?.runtimes.find(o => o.name === 'deno')?.permissions || NO_PERMISSIONS;
    }

    /** Which code runs on the runtime of a row. */
    runtimeTitle(row: IImageRow): string {
        if (this.isOfFunctions(row.environment)) return `The Edge Functions of your Supabase project run on ${row.runtimeLabel}, in a sandbox of their own`;
        return row.environment.isDefault ? `Code which names no runtime runs on ${row.runtimeLabel}` : `Code which names ${row.runtimeLabel} runs on it`;
    }

    /** What the sandboxes of a row are, one line for each : for the title of its cell. */
    sandboxesTitle(row: IImageRow): string {
        return (row.sandboxes || [])
            .map(o => {
                const memory = memoryText(o.taken, o.resources);
                const processors = o.taken?.processors !== undefined ? `, ${processorsText(o.taken.processors)}` : '';
                return `Port ${o.port} : ${o.runners} runner${o.runners === 1 ? '' : 's'}, ${o.running} running, up ${this.duration(o.ageSeconds)}, idle ${this.duration(o.idleSeconds)}${memory ? `, ${memory}` : ''}${processors}`;
            })
            .join('\n');
    }

    /** When the image of a row was built, or its build began, as a person reads it. */
    builtText(row: IImageRow): string {
        if (!row.at) return '';
        return row.state === 'building' ? `began ${this.since(row.at)}` : this.since(row.at);
    }

    builtTitle(row: IImageRow): string {
        if (!row.at && row.state === 'none') return 'It is built when the settings are saved, or when its code first runs';
        if (!row.at && row.state === 'unneeded') return 'No code is written in this language yet : its image is downloaded and built when code of it is saved, or first runs';
        if (!row.at) return '';
        return `${row.state === 'building' ? 'Began' : 'Ended'} ${new Date(row.at).toLocaleString()}${row.build?.present ? ' : the image was on the server already' : ''}`;
    }

    /** The dot of the state of an image, in the colours of the grids. */
    stateDot(state: string): string {
        return {
            ready: 'g-dot--on',
            building: 'g-dot--warn',
            failed: 'g-dot--danger',
        }[state] || 'g-dot--off';
    }

    /** Whether the cards of the language chosen show this runtime. */
    isShown(environment: ISandboxOverviewEnvironment): boolean {
        return environment.family === this.selected && environment.runtime === this.environment?.runtime && !this.isOfFunctions(environment);
    }

    /** One state for a family : failed somewhere, building somewhere, ready, not built yet, or no code of it yet. */
    stateOf(family: ESandboxFamily): TImageState {
        const states = this.buildsOf(family).map(o => o.build.state);
        if (states.includes('failed')) return 'failed';
        if (states.includes('building')) return 'building';
        if (states.includes('ready')) return 'ready';
        return this.overviewOf(family)?.needed === false ? 'unneeded' : 'none';
    }

    stateLabel(state: string): string {
        return {
            failed: 'Build failed',
            building: 'Building',
            ready: 'Ready',
            none: 'Not built yet',
            unneeded: 'No code yet',
        }[state] || state;
    }

    /** How many packages of a family are installed : the ones which are on, and named. */
    activePackages(family: ESandboxFamily): number {
        return (this.environments[family]?.packages || []).filter(o => o.active && o.name.trim()).length;
    }

    /** What changed since the last save. */
    get isDirty(): boolean {
        return this.dirtyTab('languages') || this.dirtyTab('functions') || this.dirtyTab('resources') || this.dirtyTab('images');
    }

    since(milliseconds: number): string {
        if (!milliseconds) return '';
        return this.duration((Date.now() - milliseconds) / 1000) + ' ago';
    }

    duration(seconds: number): string {
        seconds = Math.max(0, Math.round(seconds || 0));
        if (seconds < 60) return `${seconds}s`;
        if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
        if (seconds < 86400) return `${Math.floor(seconds / 3600)}h ${Math.floor((seconds % 3600) / 60)}m`;
        return `${Math.floor(seconds / 86400)}d ${Math.floor((seconds % 86400) / 3600)}h`;
    }

    trackByKey(index: number, row: IImageRow) {
        return row.key;
    }

    // ───────────────────────────────── choosing ─────────────────────────────────

    /**
     * Another runtime of the family is shown. Each runtime has its own version and Dockerfile (code names the runtime
     * it runs on) : what was shown is kept for its runtime, what the runtime chosen has is shown. The packages are the
     * ones of the family.
     */
    chooseRuntime(runtime: ISandboxRuntimeInfo) {
        const environment = this.environment;
        if (!environment || environment.runtime === runtime.name) return;
        this.syncDockerfile();
        const parked = this.parked[this.selected] = this.parked[this.selected] || {};
        parked[environment.runtime] = {
            version: environment.version,
            dockerfile: this.customDockerfile[this.selected] ? environment.dockerfile : '',
            permissions: environment.permissions || {},
        };
        const chosen = parked[runtime.name] || this.runtimeSettings({});
        delete parked[runtime.name];
        environment.runtime = runtime.name;
        environment.version = chosen.version;
        environment.dockerfile = chosen.dockerfile;
        environment.permissions = chosen.permissions || {};
        this.customDockerfile[this.selected] = !!chosen.dockerfile;
        this.packageVersions = {};
        this.loadRuntimeVersions(runtime.name);
        if (this.dockerEditor) this.dockerEditor.setValue(this.dockerfileText());
    }

    /** The versions of a runtime : the ones it suggests at once, the ones of Docker Hub when it answered. */
    async loadRuntimeVersions(runtime: string) {
        if (!runtime || this.runtimeVersions[runtime]) return;
        const info = (<ISandboxRuntimeInfo[]>[]).concat(...this.catalog.families.map(o => o.runtimes)).find(o => o.name === runtime);
        this.runtimeVersions[runtime] = info?.versions || [];
        try {
            const answer = await this.sandboxS.runtimeVersions(runtime);
            if (answer.data?.versions?.length) this.runtimeVersions[runtime] = answer.data.versions;
        } catch (e) {
            // The suggested versions stay.
        }
    }

    // ───────────────────────────────── packages ─────────────────────────────────

    searchChanged(text: string) {
        this.search.text = text;
        this.newPackage.name = text.trim();
        clearTimeout(this.searchTimer);
        if (!text.trim()) {
            this.closeSearch();
            return;
        }
        this.searchTimer = setTimeout(() => this.runSearch(), 300);
    }

    private async runSearch() {
        const registry = this.registry;
        const text = this.search.text.trim();
        if (!registry || !text) return;
        const asked = ++this.searchAsked;
        this.search.loading = true;
        this.search.open = true;
        this.search.error = '';
        try {
            const answer = await this.sandboxS.searchPackages(registry.name, text);
            if (asked !== this.searchAsked) return;
            this.search.found = answer.data?.packages || [];
        } catch (e) {
            if (asked !== this.searchAsked) return;
            this.search.found = [];
            this.search.error = e?.error?.errors?.[0]?.message || 'The registry could not be searched.';
        } finally {
            if (asked === this.searchAsked) this.search.loading = false;
        }
    }

    closeSearch() {
        clearTimeout(this.searchTimer);
        this.searchAsked++;
        this.search = {
            text: this.search.text,
            found: [],
            loading: false,
            open: false,
            error: '',
        };
    }

    pickFound(found: ISandboxFoundPackage) {
        this.newPackage = {
            name: found.name,
            version: found.version || '',
        };
        this.search.text = found.name;
        this.closeSearch();
        this.loadPackageVersions(found.name);
    }

    private versionsKey(name: string): string {
        return `${this.registry?.name}:${name}`;
    }

    versionsOf(name: string): string[] {
        return this.packageVersions[this.versionsKey(name)] || NO_VERSIONS;
    }

    async loadPackageVersions(name: string) {
        const registry = this.registry;
        name = (name || '').trim();
        if (!registry || !name || this.packageVersions[this.versionsKey(name)]) return;
        this.packageVersions[this.versionsKey(name)] = [];
        try {
            const answer = await this.sandboxS.packageVersions(registry.name, name);
            this.packageVersions[this.versionsKey(name)] = (answer.data?.versions || []).slice(0, 200);
        } catch (e) {
            delete this.packageVersions[this.versionsKey(name)];
        }
    }

    /** Whether two names are one package of npm. */
    private sameName(a: string, b: string): boolean {
        return a.trim() === b.trim();
    }

    addPackage() {
        const name = this.newPackage.name.trim();
        if (!name || !this.environment) return;
        const existing = this.environment.packages.find(o => this.sameName(o.name, name));
        if (existing) {
            existing.version = this.newPackage.version.trim();
            existing.active = true;
            this.notificationS.showInfo(`'${existing.name}' was there already : its version is now ${existing.version || 'the latest'}.`);
        } else {
            // A list of its own : the table of the packages sees a new list.
            this.environment.packages = [{
                name,
                version: this.newPackage.version.trim(),
                active: true,
            }, ...this.environment.packages];
        }
        this.newPackage = {
            name: '',
            version: '',
        };
        this.search.text = '';
        this.closeSearch();
    }

    removePackage(item: ISandboxPackage) {
        this.environment.packages = this.environment.packages.filter(o => o !== item);
    }

    // ───────────────────────────────── Dockerfile ─────────────────────────────────

    /** The Dockerfile of the selected family as the editor shows it : the account's, else the default one. */
    dockerfileText(): string {
        return this.environment?.dockerfile || this.runtime?.dockerfile || '';
    }

    toggleCustomDockerfile(on: boolean) {
        this.customDockerfile[this.selected] = on;
        if (!on) this.environment.dockerfile = '';
        else if (!this.environment.dockerfile) this.environment.dockerfile = this.runtime?.dockerfile || '';
    }

    async dockerEditorReady(editorProxy: MonacoEditorProxy) {
        this.dockerEditor = editorProxy;
        this.dockerEditor.setValue(this.dockerfileText());
        this.monacoS.addSaveCodeKeyBinding(<any>editorProxy, (ed: ICodeEditor) => this.save());
    }

    /** What the editor holds goes to the environment it shows. */
    syncDockerfile() {
        if (!this.dockerEditor || !this.environment || !this.customDockerfile[this.selected]) return;
        this.environment.dockerfile = this.dockerEditor.getValue();
    }

    resetDockerfile() {
        const text = this.runtime?.dockerfile || '';
        this.environment.dockerfile = text;
        if (this.dockerEditor) this.dockerEditor.setValue(text);
    }

    async previewDockerfile() {
        this.syncDockerfile();
        try {
            const answer = await this.sandboxS.dockerfilePreview(this.selected, this.shownPayloadOf(this.selected));
            const preview = answer.data;
            this.openReader({
                title: `Dockerfile of ${this.family.label}`,
                note: preview.error ? preview.error : `From ${preview.baseImage}. The markers are filled in : this is what the image is built from.`,
                text: preview.dockerfile,
                language: 'dockerfile',
            });
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The Dockerfile could not be made.');
        }
    }

    showBuildLog(row: IImageRow) {
        if (!row.build) return;
        this.openReader({
            title: `Build of ${row.label}${row.runtimeLabel ? ` (${row.runtimeLabel})` : ''} on ${row.serverName}`,
            note: row.build.error || row.build.image,
            text: row.build.log || (row.build.present ? 'The image was on the server already : nothing was built.' : 'Nothing was printed.'),
            language: 'plaintext',
        });
    }

    private openReader(reader: IReader) {
        this.reader = reader;
        this.readerOptions = {
            ...this.readerOptions,
            language: reader.language,
        };
        if (this.readerEditor) this.readerEditor.setValue(reader.text);
    }

    readerReady(editorProxy: MonacoEditorProxy) {
        this.readerEditor = editorProxy;
        if (this.reader) editorProxy.setValue(this.reader.text);
    }

    closeReader() {
        this.reader = null;
        this.readerEditor = null;
    }

    // ───────────────────────────────── saving ─────────────────────────────────

    /** The environment of the runtime of a family which is shown : empty rows left out, the default Dockerfile as none. */
    private shownPayloadOf(family: ESandboxFamily): ISandboxEnvironment {
        const environment = this.environments[family];
        const dockerfile = this.customDockerfile[family] ? (environment.dockerfile || '') : '';
        return {
            runtime: environment.runtime,
            packages: environment.packages.filter(o => o.name.trim()).map(o => ({
                name: o.name.trim(),
                version: (o.version || '').trim(),
                active: !!o.active,
            })),
            ...this.cleanRuntime(family, environment.runtime, {
                version: environment.version,
                dockerfile,
                permissions: environment.permissions,
            }),
        };
    }

    /** What is set for a runtime as it is saved : the default Dockerfile of the runtime as none. */
    private cleanRuntime(family: ESandboxFamily, runtime: string, of: ISandboxRuntimeSettings): ISandboxRuntimeSettings {
        const info = this.familyInfo(family)?.runtimes.find(o => o.name === runtime);
        const dockerfile = of?.dockerfile || '';
        const clean: ISandboxRuntimeSettings = {
            version: (of?.version || '').trim(),
            dockerfile: dockerfile.trim() === (info?.dockerfile || '').trim() ? '' : dockerfile,
        };
        const permissions = info?.permissions?.length ? cleanPermissions(of?.permissions) : undefined;
        if (permissions) clean.permissions = permissions;
        return clean;
    }

    /**
     * The settings of a family as they are saved : the runtime its code runs on by default with what is set for it,
     * the packages of the family, and what is set for each other runtime which has something set. `withResources` : with
     * what the sandboxes of each runtime may take of their own.
     */
    private payloadOf(family: ESandboxFamily, withResources = false): ISandboxEnvironment {
        const shown = this.shownPayloadOf(family);
        const byDefault = this.defaultRuntime[family] || shown.runtime;
        const others: { [runtime: string]: ISandboxRuntimeSettings } = {};
        for (const [name, of] of Object.entries(this.parked[family] || {})) others[name] = this.cleanRuntime(family, name, of);
        others[shown.runtime] = {
            version: shown.version,
            dockerfile: shown.dockerfile,
            ...(shown.permissions ? { permissions: shown.permissions } : {}),
        };
        const own = others[byDefault] || this.runtimeSettings({});
        delete others[byDefault];
        const payload: ISandboxEnvironment = {
            runtime: byDefault,
            version: own.version,
            packages: shown.packages,
            dockerfile: own.dockerfile,
        };
        if (cleanPermissions(own.permissions)) payload.permissions = own.permissions;
        const resourcesOf = (runtime: string) => (withResources ? cleanResources(this.ownResources[runtime]) : undefined);
        if (resourcesOf(byDefault)) payload.resources = resourcesOf(byDefault);
        // A runtime with resources of its own alone has settings too.
        for (const { name } of this.familyInfo(family)?.runtimes || []) {
            if (name !== byDefault && !others[name] && resourcesOf(name)) others[name] = this.runtimeSettings({});
        }
        const runtimes: { [runtime: string]: ISandboxRuntimeSettings } = {};
        for (const name of Object.keys(others).sort()) {
            const { permissions, ...rest } = others[name];
            const of: ISandboxRuntimeSettings = { ...rest };
            if (cleanPermissions(permissions)) of.permissions = permissions;
            if (resourcesOf(name)) of.resources = resourcesOf(name);
            if (of.version || of.dockerfile || of.permissions || of.resources) runtimes[name] = of;
        }
        if (Object.keys(runtimes).length) payload.runtimes = runtimes;
        return payload;
    }

    /** The settings of the Edge Functions as they are saved : only what is said of them. */
    private functionsPayload(): ISandboxFunctions {
        const payload = functionsPayload(this.functions);
        const permissions = cleanPermissions(this.functionsPermissions);
        if (permissions) payload.permissions = permissions;
        return payload;
    }

    /** A part of what the Save saves, as a text : the environments of the languages, the Edge Functions, what a sandbox may
     * take, or the sandboxes on the servers. */
    private snapshotOf(part: TSavedPart): string {
        if (part === 'functions') return JSON.stringify(this.functionsPayload());
        if (part === 'resources') {
            // (0 is no limit for every runtime : the same as nothing said.)
            const every = Object.entries(cleanResources(this.resources) || {}).filter(([, value]) => value !== 0);
            const own = Object.keys(this.ownResources).sort().map(name => [name, cleanResources(this.ownResources[name])]).filter(([, of]) => !!of);
            return JSON.stringify({ every, own });
        }
        if (part === 'sandboxes') {
            return JSON.stringify({
                count: this.capacity.sandboxCount || 0,
                idle: this.capacity.idleMinutes ?? null,
                servers: this.serversPayload(),
                restart: this.autoRestartSeconds || null,
            });
        }
        const environments = {};
        for (const family of this.catalog?.families || []) environments[family.family] = this.payloadOf(family.family);
        return JSON.stringify(environments);
    }

    /** The allowed origins as they are saved : their names, sorted. */
    private allowedOrigins(): string[] {
        const rows = this.allowedOriginC?.allowedOriginsGridData || this.originRows;
        return rows.map(row => row.name).filter(name => !!name).sort();
    }

    async save() {
        this.syncDockerfile();
        const refused = this.capacityRefusal() || this.resourcesRefusal();
        if (refused) {
            this.notificationS.showError(refused);
            return;
        }
        const environments = {};
        for (const family of this.catalog.families) environments[family.family] = this.payloadOf(family.family, true);
        // Only what this page owns : the other settings of the account stay as they are.
        const body = {
            'settings.sandbox.sandboxCount': this.capacity.sandboxCount || 0,
            'settings.sandbox.removeSandboxInactiveSinceMinutes': this.capacity.idleMinutes ?? null,
            'settings.sandbox.servers': this.serversPayload(),
            'settings.sandbox.automaticSandboxRestartInSeconds': this.autoRestartSeconds || null,
            'settings.sandbox.resources': cleanResources(this.resources) || {},
            'settings.sandbox.environments': environments,
            // An account without Edge Functions is left without settings for them.
            ...(this.hasFunctions ? { 'settings.sandbox.edgeFunctions': this.functionsPayload() } : {}),
            'settings.allowedOrigins': this.allowedOrigins(),
        };
        this.saving = true;
        try {
            await this.userS.put<IUser>(this.adminUserId, <any>body, { select: IModelBaseProps._id }).toPromise();
            this.notificationS.showSuccess('The settings of the sandboxes are saved. The images your code needs are being built.');
            const settings: IAPIResponse<IUserSettings> = await this.userS.getAdminSettings<IUserSettings>(this.adminUserId).toPromise();
            this.settings = settings.data || <IUserSettings>{};
            this.takeSettings(this.settings);
            if (this.dockerEditor) this.dockerEditor.setValue(this.dockerfileText());
            // The builds start on every server : their states come in a moment.
            this.watchForAWhile();
            setTimeout(() => this.loadOverview(), 1500);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The settings of the sandboxes could not be saved.');
        } finally {
            this.saving = false;
        }
    }

    async restartSandboxes() {
        try {
            await this.sandboxS.rebuild(this.selected, this.environment?.runtime);
            this.notificationS.showSuccess(`The sandboxes of ${this.runtime?.label || this.family.label} start anew on every server.`);
            this.watchForAWhile();
            setTimeout(() => this.loadOverview(), 1500);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The sandboxes could not be restarted.');
        }
    }

    ngOnDestroy(): void {
        clearTimeout(this.pollTimer);
        clearTimeout(this.searchTimer);
        this.barWatch?.disconnect();
    }
}
