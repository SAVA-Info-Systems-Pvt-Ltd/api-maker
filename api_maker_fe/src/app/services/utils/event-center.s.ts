import { EventEmitter, Injectable } from '@angular/core';
import { BehaviorSubject, fromEvent, Observable, Subject } from 'rxjs';
import { IEventData } from '../../../../common/app/enums/IFormDataInstance';
import { ICollection } from '../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../interfaces/shared/db/IDatabase';
import { IItemInterface } from '../../interfaces/shared/IItemInterface';
import { IAmEvent, IAmEventListener, ITriggerOnApi } from '../../interfaces/shared/models/IAmEvent';
import { IApiUser } from '../../interfaces/shared/models/IApiUser';
import { ICustomApi } from '../../interfaces/shared/models/ICustomApi';
import { IDBMigration } from '../../interfaces/shared/models/IDBMigration';
import { IGroup, IGroupModelApisRegex } from '../../interfaces/shared/models/IGroup';
import { IInstance } from '../../interfaces/shared/models/IInstance';
import { ILogProfile } from '../../interfaces/shared/models/ILogProfile';
import { IProcessInitializer } from '../../interfaces/shared/models/IProcessInitializer';
import { IScheduler } from '../../interfaces/shared/models/IScheduler';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IWebSocketEvents } from '../../interfaces/shared/models/IWebSocketEvents';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { IPrimeNGTreeBaseItem } from '../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { HeaderC } from '../../shared/c/header/header.c';
import { IBaseDropdown } from '../../interfaces/shared/IBaseDropdown';

@Injectable({ providedIn: 'root' })
export class EventCenterS {
    headerC: HeaderC;

    /** The Cmd/Ctrl+K page search : emit on `open` to show it (the search box of the top header does). */
    globalSearch = {
        open: new Subject<void>(),
    };

    instance = {
        selectedInstances: new BehaviorSubject<IInstance[]>([]),
    };

    database = {
        selectedDatabases: new BehaviorSubject<IDatabase[]>(undefined),
    };

    collection = {
        selectedCollections: new BehaviorSubject<ICollection[]>(undefined),
    };

    apiCell = {
        // checkIsHavingSchemaAPI: new Subject(),
        eventChannelSchema: new EventEmitter<IEventData>(),
    };

    group = {
        selectedGroups: new BehaviorSubject<(IGroup & ILogProfile)[]>([]),

        instanceIds: new BehaviorSubject<string[]>([]),
        databaseNames: new BehaviorSubject<string[]>([]),
        collectionNames: new BehaviorSubject<string[]>([]),
        supportedApiIds: new BehaviorSubject<string[]>([]),
        fields: new BehaviorSubject<string[]>([]),
        customApiIds: new BehaviorSubject<string[]>([]),
        systemApiIds: new BehaviorSubject<string[]>([]),
        eventIds: new BehaviorSubject<string[]>([]),
        schedulersIds: new BehaviorSubject<string[]>([]),
        webSocketIds: new BehaviorSubject<string[]>([]),

        supportedAPIs: new BehaviorSubject<ISupportedAPI[]>([]),
        schemaFields: new BehaviorSubject<IPrimeNGTreeBaseItem[]>([]),
        customApis: new BehaviorSubject<ICustomApi[]>([]),
        systemApis: new BehaviorSubject<ISupportedAPI[]>([]),
        eventsApis: new BehaviorSubject<IAmEvent[]>([]),
        schedulersApis: new BehaviorSubject<IScheduler[]>([]),
        webSocketApis: new BehaviorSubject<IWebSocketEvents[]>([]),

        selectedSupportedAPIs: new BehaviorSubject<any[]>([]),
        selectedFunctions: new BehaviorSubject<any[]>([]),
        selectedSystemApis: new BehaviorSubject<any[]>([]),
        selectedEvents: new BehaviorSubject<any[]>([]),
        selectedSchedulers: new BehaviorSubject<any[]>([]),
        selectedWebSocket: new BehaviorSubject<any[]>([]),

        apisRegex: <IGroupModelApisRegex>{
            allInstances: false,
            allDatabases: false,
            allCollections: false,
            allInstanceApis: false,
            allFields: false,
            allCustomApis: false,
            allSystemApis: false,
            allEvents: false,
            allSchedulers: false,
            allWebSocketEvents: false,
        },
    };

    filterInLog = {

        instanceIds: new BehaviorSubject<string[]>([]),

        databaseIds: new BehaviorSubject<string[]>([]),
        databaseNames: new BehaviorSubject<string[]>([]),

        collectionIds: new BehaviorSubject<string[]>([]),
        collectionNames: new BehaviorSubject<string[]>([]),

        supportedApiIds: new BehaviorSubject<string[]>([]),
        supportedApiNames: new BehaviorSubject<string[]>([]),

        fields: new BehaviorSubject<string[]>([]),
        functionIds: new BehaviorSubject<string[]>([]),
        systemApiIds: new BehaviorSubject<string[]>([]),
        eventIds: new BehaviorSubject<string[]>([]),
        schedulersIds: new BehaviorSubject<string[]>([]),
        webSocketIds: new BehaviorSubject<string[]>([]),

        supportedAPIs: new BehaviorSubject<ISupportedAPI[]>([]),
        schemaFields: new BehaviorSubject<IPrimeNGTreeBaseItem[]>([]),
        functions: new BehaviorSubject<ICustomApi[]>([]),
        systemApis: new BehaviorSubject<ISupportedAPI[]>([]),
        eventsApis: new BehaviorSubject<IAmEvent[]>([]),
        schedulersApis: new BehaviorSubject<IScheduler[]>([]),
        webSocketApis: new BehaviorSubject<IWebSocketEvents[]>([]),
        refreshGrid: new BehaviorSubject<any>(undefined),

        apisRegex: {
            allInstances: false,
            allCustomApis: false,
            allSystemApis: false,
            allEvents: false,
            allSchedulers: false,
            allWebSocketEvents: false,
        },
    };

    eventTrigger = {
        allApiIds: [],
        triggerOnApisArr: <ITriggerOnApi[]>[],
    };

    apiCategory = {
        selectedApiCategory: new BehaviorSubject<IItemInterface[]>([]),
    };

    user = {
        selectedUsers: new BehaviorSubject<IUser[]>([]),
    };

    apiUser = {
        selectedApiUsers: new BehaviorSubject<IApiUser[]>([]),
        selectedGroups: new BehaviorSubject<string[]>([]),
    };

    functions = {
        selectedFunctions: new BehaviorSubject<ICustomApi[]>([]),
    };

    webSocketEvents = {
        selectedWebSocketEvents: new BehaviorSubject<IWebSocketEvents[]>([]),
    };

    amEvents = {
        selectedEvents: new BehaviorSubject<IAmEvent[]>([]),
        selectedEventListeners: new BehaviorSubject<IAmEventListener[]>([]),
    };

    dbMigration = {
        selectedDbMigration: new BehaviorSubject<IDBMigration>(undefined),
        detectChanges: new BehaviorSubject<any>(undefined),
        detectChangesForm: new BehaviorSubject<any>(undefined),
    };

    processInitializers = {
        selectedInitializer: new BehaviorSubject<IProcessInitializer>(undefined),
        detectChanges: new BehaviorSubject<any>(undefined),
        detectChangesForm: new BehaviorSubject<any>(undefined),
    };

    // systemApis: {
    //     apis: BehaviorSubject<ISystemApiSettings[]>;
    // } = {
    //     apis: new BehaviorSubject([]),
    // };

    // schedulers = {
    //     selectedSchedulers: new BehaviorSubject<IScheduler[]>([]),
    // };

    // intervals = {
    //     selectedIntervals: new BehaviorSubject<IScheduler[]>([]),
    // };

    colApi = {
        selectedApi: new BehaviorSubject<ISupportedAPI>(undefined),
    };

    insDBCol = {
        instance: new BehaviorSubject<IInstance>(undefined),
        database: new BehaviorSubject<IDatabase>(undefined),
        collection: new BehaviorSubject<ICollection>(undefined),
    };

    apiList = {
        testCurrentCode: new EventEmitter<any>(),
    };

    dashboard = {
        refreshGrid: new BehaviorSubject<any>(undefined),
    };

    // Keep it a Subject (not a BehaviorSubject). It is a one time notification, not a state.
    // As a BehaviorSubject it stayed `true` for the whole session (nobody pushed `false` back),
    // so every later subscriber replayed it on subscribe and reloaded/reset itself on page open.
    schemaSaved = new Subject<boolean>();
    hookTypeChangedInTestingPage = new Subject<any>();
    customApiSavedAndUpdate = new BehaviorSubject<boolean>(false);
    schedulerSavedAndUpdate = new BehaviorSubject<boolean>(false);
    dbMigrationSavedAndUpdate = new BehaviorSubject<boolean>(false);
    processInitializersSavedAndUpdate = new BehaviorSubject<boolean>(false);
    eventListenersSavedAndUpdate = new BehaviorSubject<IEventData>(undefined);

    // register this subject to listen window resize events.
    windowResize: Observable<Event>;

    constructor() {
    }

    addWindowResizeListener() {
        this.windowResize = fromEvent(window, 'resize');
    }
}
