import { Location } from '@angular/common';
import { Injectable } from '@angular/core';
import { Router } from '@angular/router';
import { BehaviorSubject } from 'rxjs';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EAPIId } from '../../enums/shared/EAPIId';
import { ENavigationMenu } from '../../enums/shared/ENavigationMenu';
import { ILogProfile, ILogProfile_P, ILogProfile_S } from '../../interfaces/shared/models/ILogProfile';
import { ELogFilterField, ILogFieldFilter } from '../../interfaces/shared/models/ILogSearch';
import { IUser } from '../../interfaces/shared/models/IUser';
import { encodeState, FOCUS_RANGE_MINUTES, ILogExplorerFocus } from '../../modules/utility/log-table/log-explorer/log-explorer.helpers';
import { InstanceS } from '../models/instance.s';
import { LogProfileS } from '../models/logProfile.s';

/** What a grid row is, as far as its logs are concerned. */
export enum ELogItemKind {
    CUSTOM_API = 'CUSTOM_API',
    INSTANCE_API = 'INSTANCE_API',
    SYSTEM_API = 'SYSTEM_API',
    EVENT = 'EVENT',
    SCHEDULER = 'SCHEDULER',
    WEB_SOCKET_EVENT = 'WEB_SOCKET_EVENT',
}

/**
 * One item of a grid whose logs can be opened.
 *
 * `name` is what the log profile and the log store know the item by : the name of a custom API, an event or a
 * scheduler, the name of a system API, the id of a WebSocket event ("Custom APIs:Hello World").
 */
export interface ILogItem {
    kind: ELogItemKind;
    name?: string;
    /** EAPIId of a system API or of an instance API. */
    apiId?: string;
    // An instance API is one API of one collection.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
}

export interface ILogAccessState {
    /** False until the first answer of the backend : nothing is known yet, so nothing is offered. */
    loaded: boolean;
    /** The log database is configured. Without it no log is written at all. */
    isLogsSetupDone: boolean;
    /** The default log profile of the account : the one which decides what is logged. `null` when there is none. */
    profile: ILogProfile;
}

/** How the Log Explorer names each kind of item in its title. */
const KIND_LABELS: { [kind in ELogItemKind]: string } = {
    [ELogItemKind.CUSTOM_API]: 'Custom API',
    [ELogItemKind.INSTANCE_API]: 'Instance API',
    [ELogItemKind.SYSTEM_API]: 'System API',
    [ELogItemKind.EVENT]: 'Event',
    [ELogItemKind.SCHEDULER]: 'Scheduler',
    [ELogItemKind.WEB_SOCKET_EVENT]: 'WebSocket event',
};

/**
 * Whether the log profile writes a log for this item.
 *
 * The same decision the backend takes for every call (`LogUtils.shouldSaveLog`), read the other way round :
 * there it is "does this call get a log", here it is "do the calls of this item get one". Pure, the grids ask
 * it for every row.
 */
export function isLoggingEnabled(profile: ILogProfile_P, item: ILogItem): boolean {
    if (!profile || !item) return false;
    const all = profile.apisRegex || <ILogProfile['apisRegex']>{};
    const names = profile.queryParams || <ILogProfile['queryParams']>{};
    const has = (list: string[], value: string) => !!value && (list || []).indexOf(value) >= 0;

    switch (item.kind) {
    case ELogItemKind.CUSTOM_API:
        return !!all.allCustomApis || has(names.customApiNames, item.name);
    case ELogItemKind.SCHEDULER:
        return !!all.allSchedulers || has(names.schedulerNames, item.name);
    case ELogItemKind.EVENT:
        return !!all.allEvents || has(names.eventNames, item.name);
    case ELogItemKind.WEB_SOCKET_EVENT:
        return !!all.allWebSocketEvents || has(names.webSocketEventNames, item.name);
    case ELogItemKind.SYSTEM_API:
        // "Emit event" is logged for the events the profile selects, not as a system API of its own.
        if (item.apiId === EAPIId.EMIT_EVENT) return !!all.allEvents || !!names.eventNames?.length;
        return !!all.allSystemApis || has(names.systemApiNames, item.apiId);
    case ELogItemKind.INSTANCE_API: {
        if (all.allInstances) return true;
        const instanceName = `${item.instanceName || ''}`;
        if (!has(names.instanceNames, instanceName)) return false;
        if (all.allDatabases) return true;
        const databaseId = `${instanceName}:${item.databaseName}`;
        if (!has(names.databaseNames, databaseId)) return false;
        if (all.allCollections) return true;
        const collectionId = `${databaseId}:${item.collectionName}`;
        if (!has(names.collectionNames, collectionId)) return false;
        return !!all.allInstanceApis || has(names.supportedApiNames, `${collectionId}:${item.apiId}`);
    }
    default:
        return false;
    }
}

/**
 * What the Log Explorer is opened with for the logs of one item : its name for the title, and the filter
 * clauses which select its logs. `apiIdentity` is the indexed way to one API, so it is used wherever a log
 * carries one.
 */
export function logFocusOf(item: ILogItem): ILogExplorerFocus {
    const clause = (field: ELogFilterField, value: string): ILogFieldFilter => ({
        field,
        values: [value],
    });
    const focus = (category: EAPICategory, label: string, by: ILogFieldFilter, trail?: string[]): ILogExplorerFocus => ({
        kind: KIND_LABELS[item.kind],
        label,
        trail,
        fields: [clause(ELogFilterField.category, category), by],
    });

    switch (item.kind) {
    case ELogItemKind.CUSTOM_API:
        return focus(EAPICategory.CUSTOM_APIS, item.name, clause(ELogFilterField.apiIdentity, item.name));
    case ELogItemKind.SCHEDULER:
        return focus(EAPICategory.SCHEDULERS, item.name, clause(ELogFilterField.apiIdentity, item.name));
    case ELogItemKind.WEB_SOCKET_EVENT:
        return focus(EAPICategory.WEB_SOCKET_EVENT, item.name, clause(ELogFilterField.apiIdentity, item.name));
    case ELogItemKind.EVENT:
        // An event runs through the "Emit event" system API, its logs are filed there under "event:<name>".
        return focus(EAPICategory.SYSTEM_APIS, item.name, clause(ELogFilterField.apiIdentity, `event:${item.name}`));
    case ELogItemKind.SYSTEM_API:
        // Every "Emit event" log is filed under its event, so those are found by the name of the system API.
        if (item.apiId === EAPIId.EMIT_EVENT) return focus(EAPICategory.SYSTEM_APIS, item.name, clause(ELogFilterField.systemApiName, item.name));
        return focus(EAPICategory.SYSTEM_APIS, item.name, clause(ELogFilterField.apiIdentity, item.name));
    case ELogItemKind.INSTANCE_API: {
        const instanceName = `${item.instanceName || ''}`;
        const identity = [instanceName, item.databaseName, item.collectionName, item.apiId].join(':');
        return focus(EAPICategory.INSTANCES, item.name || item.apiId, clause(ELogFilterField.apiIdentity, identity),
            [instanceName, item.databaseName, item.collectionName]);
    }
    default:
        return null;
    }
}

/** The `s` parameter of the Log Explorer for the logs of one item, most recent first. */
export function logExplorerStateOf(item: ILogItem): string {
    const focus = logFocusOf(item);
    if (!focus) return null;
    return encodeState({
        focus,
        rangeMinutes: FOCUS_RANGE_MINUTES,
        sort: 'newest',
    });
}

/**
 * Tells the grids which of their rows write logs, and where those logs are.
 *
 * It keeps the two facts that decide it : whether the log database is configured, and the default log profile of
 * the account. Both are read once for all the rows of a page (a page of grids creates hundreds of log buttons at
 * the same moment), and read again when a page is opened later, so a profile changed on the Log Profile page is
 * what the next grid shows.
 */
@Injectable({ providedIn: 'root' })
export class LogAccessS {
    readonly state = new BehaviorSubject<ILogAccessState>({
        loaded: false,
        isLogsSetupDone: false,
        profile: null,
    });

    /** Rows created within this long of an answer use it. A page opened later asks again. */
    private readonly freshForMS = 5000;
    /** The log database is configured by the root user and rarely changes. */
    private readonly setupFreshForMS = 5 * 60 * 1000;

    private loadedAt = 0;
    private setupLoadedAt = 0;
    private loading: Promise<void> = null;

    constructor(
        private logProfileS: LogProfileS,
        private instanceS: InstanceS,
        private authCS: AuthCS<IUser>,
        private router: Router,
        private location: Location,
    ) {
    }

    /** Reads the state again unless it was read a moment ago. Safe to call from every row. */
    ensureFresh(): Promise<void> {
        if (this.loading) return this.loading;
        if (this.loadedAt && Date.now() - this.loadedAt < this.freshForMS) return Promise.resolve();

        this.loading = this.load().finally(() => {
            this.loading = null;
        });
        return this.loading;
    }

    private async load() {
        let isLogsSetupDone = this.state.value.isLogsSetupDone;
        let profile: ILogProfile = null;
        try {
            if (!this.setupLoadedAt || Date.now() - this.setupLoadedAt >= this.setupFreshForMS) {
                isLogsSetupDone = (await this.instanceS.getExternalSetupStatus().toPromise()).data?.isLogsSetupDone === true;
                this.setupLoadedAt = Date.now();
            }
            if (isLogsSetupDone) {
                const profiles = (await this.logProfileS.query<ILogProfile[]>({
                    find: <ILogProfile_P>{
                        user: this.authCS.getUserId(),
                        isDefault: true,
                        active: true,
                    },
                    select: <ILogProfile_S>{
                        name: 1,
                        apisRegex: 1,
                        queryParams: 1,
                    },
                    limit: 1,
                }).toPromise()).data;
                profile = profiles?.[0] || null;
            }
        } catch (e) {
            // No answer : nothing is known, so no log button is offered. The next page asks again.
            isLogsSetupDone = false;
            this.setupLoadedAt = 0;
        }

        this.loadedAt = Date.now();
        this.state.next({
            loaded: true,
            isLogsSetupDone,
            profile,
        });
    }

    /** The calls of this item are written to the log store. */
    isEnabled(item: ILogItem): boolean {
        const state = this.state.value;
        return state.loaded && state.isLogsSetupDone && isLoggingEnabled(state.profile, item);
    }

    /** Address of the Log Explorer on the logs of this item, ready for the `href` of a link. */
    urlOf(item: ILogItem): string {
        const state = logExplorerStateOf(item);
        if (!state) return null;
        const tree = this.router.createUrlTree([ENavigationMenu.LogTable], { queryParams: { s: state } });
        return this.location.prepareExternalUrl(this.router.serializeUrl(tree));
    }
}
