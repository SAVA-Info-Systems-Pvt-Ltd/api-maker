import { Injectable } from '@angular/core';
import {
    CM_NO_UNDO,
    cmAction,
    cmCount,
    cmName,
    cmStrong,
    cmTarget,
    confirmDelete,
    confirmDeleteSelected,
    confirmMessage,
} from 'common/app/utils/confirm-message';

@Injectable({ providedIn: 'root' })
export class ConstantsS {
    DATE_FORMAT_USER: string = 'DD-MM-YYYY';
    DATETIME_FORMAT_USER: string = 'DD-MM-YYYY hh:mm A';

    header = {
        restartAllProcessesConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Restart')} ${cmStrong('every process')} on ${cmStrong('all servers')}?`,
            details: ['This page waits 15 seconds for them to start again, then reloads.'],
        }),
        restartAllSandboxesConfirm: confirmMessage({
            tone: 'warning',
            question: `${cmAction('Restart')} ${cmStrong('all your sandboxes')} on ${cmStrong('all servers')}?`,
            details: ['They stop now and start again with the next requests.'],
        }),
    };

    localClientSyncToken = {
        generateConfirm: (replacesToken: boolean) => confirmMessage({
            tone: replacesToken ? 'warning' : 'info',
            question: `${cmAction('Generate')} a ${replacesToken ? 'new ' : ''}sync token for the local client?`,
            details: [replacesToken ? 'It replaces the current token : a local client which uses the old one can not sync until it gets the new one.' : ''],
        }),
        removeConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the ${cmStrong('sync token')} of the local client?`,
            details: ['The local client can not sync until a new token is generated.'],
        }),
    };

    tokenGenerator = {
        removePermanentConfirm: (name?: string) => confirmDelete('token generator', name, [
            'Its fields generator, token generator and token validator are deleted with it.',
        ]),
    };

    instance = {
        inactiveConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Deactivate')} ${cmTarget('instance', name)}?`,
            details: ['Its APIs stop working until you activate it again.'],
        }),
        removePermanent: 'Instance permanently removed.',
        removePermanentConfirm: (name?: string) => confirmDelete('instance', name, [
            'Its schemas, hooks and settings go with it. The data in its databases is not touched.',
        ]),
        removePermanentError: 'Permanently instance removal operation failed.',
        active: 'Instance is now active',
        activeError: 'Making instance active operation failed.',
        inactive: 'Instance is now inactive',
        inactiveError: 'Making instance inactive operation failed.',
        cloneSuccess: `Instance cloned successfully.`,
        cloneError: `Unable to clone instance.`,
        defaultUnreachable: 'This "mongodb" instance was created for you with a sample connection string, and the server can not connect to it. '
            + 'Add a new instance with your own database, or put the proper connection string in your secret (Secrets page, key "common.connectionString.mongodb").',
    };

    instanceCollectionSettings = {
        removePermanent: 'Collection Settings permanently removed.',
        removePermanentConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the ${cmStrong('settings of this collection')}?`,
            warning: CM_NO_UNDO,
        }),
        removePermanentError: 'Permanently collection settings removal operation failed.',
    };

    instanceDatabaseSettings = {
        removePermanent: 'Database Settings permanently removed.',
        removePermanentConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the ${cmStrong('settings of this database')}?`,
            warning: CM_NO_UNDO,
        }),
        removePermanentError: 'Permanently database settings removal operation failed.',
    };

    instanceApiSettings = {
        removePermanent: 'API Settings permanently removed.',
        removePermanentConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the ${cmStrong('settings of this API')}?`,
            warning: CM_NO_UNDO,
        }),
        removePermanentError: 'Permanently API settings removal operation failed.',
    };

    database = {
        removePermanent: 'Database permanently removed.',
        removePermanentConfirm: (name?: string) => confirmDelete('database', name, ['The database is dropped with all its collections and their data.']),
        removePermanentError: 'Permanently database removal operation failed.',

        compactConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Compact')} every collection of ${cmTarget('database', name)}?`,
            details: [
                'Compacting rewrites the collection files to release unused disk space.',
                'It can take a long time and puts extra load on the database, so prefer a maintenance window.',
            ],
        }),
        compactSuccess: 'Database compact completed.',
        compactError: 'Database compact operation failed.',
        compactStatsError: 'Unable to load collection storage details.',

        compactInstanceConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Compact')} every collection of every database of ${cmTarget('instance', name)}?`,
            details: [
                'Compacting rewrites the collection files to release unused disk space, one database after the other.',
                'The admin, config and local databases of MongoDB are left alone.',
                'It can take a long time and puts extra load on the database, so prefer a maintenance window.',
            ],
        }),
        compactInstanceSuccess: 'Instance compact completed.',
        compactInstanceError: 'Instance compact operation failed.',
    };

    collection = {
        removePermanent: 'Collection permanently removed.',
        removePermanentConfirm: (name?: string) => confirmDelete('collection', name, ['It is dropped from the database with all its data.']),
        removePermanentError: 'Permanently collection removal operation failed.',
    };

    schema = {
        removePermanent: 'Schema permanently removed.',
        removePermanentConfirm: (collectionName?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the schema of ${cmTarget('collection', collectionName)}?`,
            details: ['The data of the collection stays as it is.'],
            warning: CM_NO_UNDO,
        }),
        removePermanentError: 'Permanently schema removal operation failed.',
    };

    group = {
        removePermanentConfirm: (name?: string) => confirmDelete('group', name, ['It is also removed from every hook which refers to it.']),
        removePermanent: 'Group permanently removed.',
        removePermanentError: 'Permanently group removal operation failed.',
        addSuccess: 'Group added successfully.',
        editSuccess: 'Group edited successfully.',

        cloneSuccess: `Group cloned successfully.`,
        cloneError: `Unable to clone group.`,

        // The note shown in place of a grid when its "All …" box is ticked. The widgets are shared : a group says
        // what it permits, the Log Profile page what it logs (LogProfileLayoutC sets the verb while it is open).
        allNotesVerb: <'Permitted' | 'Logged'> 'Permitted',
        get allInstancesPermitted() { return `All Instances ${this.allNotesVerb}`; },
        get allDatabasesPermitted() { return `All Databases ${this.allNotesVerb}`; },
        get allCollectionsPermitted() { return `All Collections ${this.allNotesVerb}`; },
        get allApisPermitted() { return `All Apis ${this.allNotesVerb}`; },
        get allFieldsPermitted() { return `All Fields ${this.allNotesVerb}`; },
        get allCustomApisPermitted() { return `All Custom APIs ${this.allNotesVerb}`; },
        get allSystemApisPermitted() { return `All System APIs ${this.allNotesVerb}`; },
        get allAmEventsPermitted() { return `All Events ${this.allNotesVerb}`; },
        get allSchedulersPermitted() { return `All Schedulers ${this.allNotesVerb}`; },
        get allWebSocketEventsPermitted() { return `All WebSocket Events ${this.allNotesVerb}`; },
    };

    apiUser = {
        removePermanentConfirm: (name?: string) => confirmDelete('API user', name),
        removePermanent: 'API User permanently removed.',
        removePermanentError: 'Permanently API user removal operation failed.',
        addSuccess: 'API user added successfully.',
        editSuccess: 'API user edited successfully.',
        passwordError: 'Please select the password path : the key of your default secret which holds the password.',
    };

    functions = {
        removePermanentConfirm: (name?: string) => confirmDelete('custom API', name),
        removePermanent: 'Custom API permanently removed.',
        removePermanentError: 'Permanently custom API removal operation failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'custom API', 'custom APIs'),
        removePermanentBulk: (count: number) => `${count} custom APIs permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected custom APIs failed.',
        addSuccess: 'Custom API added successfully.',
        editSuccess: 'Custom API edited successfully.',
    };

    amEvents = {
        removePermanentConfirm: (name?: string) => confirmDelete('event', name),
        cloneConfirm: (name?: string) => confirmMessage({
            tone: 'info',
            question: `${cmAction('Clone')} ${cmTarget('event', name)}?`,
            details: ['The copy gets a generated name, which you can change afterwards.'],
        }),
        removePermanent: 'Event permanently removed.',
        removePermanentError: 'Permanently event removal operation failed.',
        addSuccess: 'Event added successfully.',
        editSuccess: 'Event edited successfully.',
        cloneSuccess: `Event cloned successfully.`,
        cloneError: `Unable to clone event.`,
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'event', 'events'),
        removePermanentBulk: (count: number) => `${count} events permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected events failed.',
    };

    amEventListeners = {
        removePermanentConfirm: (name?: string) => confirmDelete('event listener', name),
        removePermanent: 'Event listener permanently removed.',
        removePermanentError: 'Permanently removal of event listener, operation failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'event listener', 'event listeners'),
        removePermanentBulk: (count: number) => `${count} event listeners removed.`,
        addSuccess: 'Event listener added successfully.',
        editSuccess: 'Event listener edited successfully.',
    };

    apiHook = {
        removePermanentConfirm: (name?: string) => confirmDelete('API hook', name),
        removePermanent: 'API hook permanently removed.',
    };

    systemApi = {
        removePermanentConfirm: (name?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} the settings of ${cmTarget('system API', name)}?`,
            warning: CM_NO_UNDO,
        }),
        removePermanent: 'System API setting permanently removed.',
        removePermanentError: 'Permanently System API setting removal operation failed.',
        addSuccess: 'System API setting added successfully.',
        editSuccess: 'System API setting edited successfully.',
    };

    schedulers = {
        removePermanentConfirm: (name?: string) => confirmDelete('scheduler', name),
        removePermanent: 'Scheduler permanently removed.',
        removePermanentError: 'Permanently Scheduler removal operation failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'scheduler', 'schedulers'),
        removePermanentBulk: (count: number) => `${count} schedulers permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected schedulers failed.',
        addSuccess: 'Scheduler added successfully.',
        editSuccess: 'Scheduler edited successfully.',
        cloneSuccess: `Scheduler cloned successfully.`,
        cloneError: `Unable to clone scheduler.`,
    };

    interval = {
        removePermanentConfirm: (name?: string) => confirmDelete('interval', name),
        removePermanent: 'Interval permanently removed.',
        removePermanentError: 'Permanently Interval removal operation failed.',
        addSuccess: 'Interval added successfully.',
        editSuccess: 'Interval edited successfully.',
    };

    cache = {
        // The "Clear Logs" button of the dashboard summary resets the caches (instances/cache/reset).
        removePermanentConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Clear')} the ${cmStrong('cache')}?`,
            details: ['Everything it keeps in Redis is removed, and loaded again on the next requests.'],
        }),
        reset: 'Cache reset successfully.',
    };

    apiList = {
        confirmSchemaCreation: confirmMessage({
            tone: 'info',
            question: `${cmAction('Generate')} a schema for this collection?`,
            details: ['Your data is not changed, and the APIs of the collection become more robust.'],
        }),
    };

    amUserSandboxDepSetting = {
        removePermanentConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Remove')} ${cmTarget('sandbox dependency', name)}?`,
        }),
        removePermanentAllowedOriginConfirm: (origin?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Remove')} ${cmTarget('allowed origin', origin)}?`,
        }),
        removePermanent: 'Settings edited successfully.',
        removePermanentError: 'Permanently removal of Sandbox Dependencies, operation failed.',
        addSuccess: 'Settings added successfully.', // keep it generic
        addError: 'Sandbox Dependencies update operation failed.',
        editSuccess: 'Settings edited successfully.', // keep it generic
    };

    redis = {
        removePermanentConfirm: (keys: string[]) => (keys.length === 1
            ? confirmDelete('Redis key', keys[0])
            : confirmDeleteSelected(keys.length, 'Redis key', 'Redis keys')),
        flushAllConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Remove')} ${cmStrong('every key')} the server added to Redis?`,
            details: ['The cached data is loaded again on the next requests.'],
        }),
        addSuccess: 'Redis Key added successfully.',
        editSuccess: 'Redis Key edited successfully.',
        removePermanent: 'Redis Key permanently removed.',
        removePermanentError: 'Permanently Redis Key removal operation failed.',
        setupExternalRedis: 'Please provide redis connection details from root user.',
    };

    logProfile = {
        removePermanentConfirm: (name?: string) => confirmDelete('log profile', name),
        removePermanent: 'Log Profile permanently removed.',
        removePermanentError: 'Permanently Log Profile removal operation failed.',
        addSuccess: 'Log Profile added successfully.',
        editSuccess: 'Log Profile edited successfully.',
        cloneSuccess: `Log profile cloned successfully.`,
        cloneError: `Unable to clone log profile.`,
        defaultMark: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Activate')} ${cmTarget('log profile', name)}?`,
            details: ['It becomes the default log profile of your account.'],
        }),
    };

    secrets = {
        cloneSuccess: `Secret cloned successfully.`,
        cloneError: `Unable to clone secret.`,
    };

    dbMigration = {
        removePermanentConfirm: (name?: string) => confirmDelete('database migration script', name),
        playConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Run')} ${cmTarget('database migration script', name)} now?`,
            details: ['Its code runs against your databases.'],
        }),
        playAllConfirm: (count: number) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Run')} the ${cmStrong(count === 1 ? 'selected database migration script' : `${count} selected database migration scripts`)} now?`,
            details: ['Their code runs against your databases.'],
        }),
        markAllConfirm: (count: number) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Mark')} the ${cmStrong(count === 1 ? 'selected database migration script' : `${count} selected database migration scripts`)} as executed?`,
            details: ['They do not run : they are only recorded as executed, so deploys skip them.'],
        }),
        removePermanent: 'Database migration permanently removed.',
        removePermanentError: 'Permanently system migration removal operation failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'database migration script', 'database migration scripts'),
        removePermanentBulk: (count: number) => `${count} database migrations permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected database migrations failed.',
        playError: 'Unable to execute database migration script.',
        addSuccess: 'Database migration added successfully.',
        editSuccess: 'Database migration edited successfully.',
        inactiveConfirm: (name?: string) => confirmMessage({
            tone: 'warning',
            question: `${cmAction('Deactivate')} ${cmTarget('database migration script', name)}?`,
        }),
        inactive: 'Database migration is now inactive',
        inactiveError: 'Making database migration inactive operation failed.',
        active: 'Database migration is now active',
        activeError: 'Making database migration active operation failed.',
        cloneSuccess: `Database migration cloned successfully.`,
        cloneError: `Unable to clone database migration.`,
    };

    processInitializer = {
        removePermanentConfirm: (name?: string) => confirmDelete('process initializer', name),
        addSuccess: 'Process initializer added successfully.',
        editSuccess: 'Process initializer edited successfully.',
        cloneSuccess: `Process initializer cloned successfully.`,
        cloneError: `Unable to clone process initializer.`,
        removePermanent: 'Process initializer permanently removed.',
        removePermanentError: 'Permanently process initializer removal operation failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'process initializer', 'process initializers'),
        removePermanentBulk: (count: number) => `${count} Process Initializers permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected Process Initializers failed.',
    };

    instanceHook = {
        removePermanentConfirm: (name?: string) => confirmDelete('instance hook', name),
        removePermanent: 'Instance hook permanently removed.',
        removePermanentError: 'Permanently instance hook removal operation failed.',
    };

    databaseHook = {
        removePermanentConfirm: (name?: string) => confirmDelete('database hook', name),
        removePermanent: 'Database hook permanently removed.',
        removePermanentError: 'Permanently database hook removal operation failed.',
    };

    collectionHook = {
        removePermanentConfirm: (name?: string) => confirmDelete('collection hook', name),
        removePermanent: 'Collection hook permanently removed.',
        removePermanentError: 'Permanently collection hook removal operation failed.',
    };

    logTable = {
        clearAllLogsConfirm: confirmMessage({
            tone: 'danger',
            question: `${cmAction('Clear')} ${cmStrong('all the logs')} of your account?`,
            warning: CM_NO_UNDO,
        }),
        setupExternalLogs: 'Please provide logging database connection details from root user.',
    };

    indexing = {
        removeIndexConfirmation: (name?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Drop')} ${cmTarget('index', name)}?`,
            details: ['It is dropped from the database : the queries which use it can become slower.'],
        }),
    };

    git = {
        syncConfirmation: (branch?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Pull')} the latest changes of ${cmTarget('branch', branch)}?`,
            details: ['Your current changes are replaced by the content of the branch.'],
            warning: CM_NO_UNDO,
        }),
        syncConfirmationWithPullWithoutSecret: (branch?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Pull')} the latest changes of ${cmTarget('branch', branch)}, without secrets?`,
            details: [
                'Your current changes are replaced by the content of the branch.',
                'API users are pulled with their passwords. Where that fails, a secret value is set instead : check those secrets after the pull.',
            ],
            warning: CM_NO_UNDO,
        }),
        syncSuccess: 'Sync completed successfully.',
        createBranchSuccess: 'Branch created successfully.',
        branchExists: 'Branch already exists.',
        deleteBranchSuccess: 'Branch deleted successfully.',
        revertConfirmation: (filePath?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Revert')} the changes of ${filePath ? cmName(filePath) : `this ${cmStrong('item')}`}?`,
            details: ['It goes back to its version in git.'],
            warning: 'Your current changes to it are lost.',
        }),
        revertConfirmationAll: (count: number) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Revert')} the ${cmStrong(cmCount(count, 'selected item', 'selected items'))} and the items which depend on them?`,
            details: ['They go back to their version in git.'],
            warning: 'Your current changes to them are lost.',
        }),
        deleteBranchConfirmation: (branch?: string) => confirmMessage({
            tone: 'danger',
            question: `${cmAction('Delete')} ${cmTarget('branch', branch)} from the remote repository?`,
            warning: CM_NO_UNDO,
        }),
    };

    webSocketEvents = {
        removePermanentConfirm: (name?: string) => confirmDelete('WebSocket event', name),
        removePermanent: 'WebSocket event permanently removed.',
        removePermanentError: 'Permanently removal operation of websocket event is failed.',
        removePermanentBulkConfirm: (count: number) => confirmDeleteSelected(count, 'WebSocket event', 'WebSocket events'),
        removePermanentBulk: (count: number) => `${count} websocket events permanently removed.`,
        removePermanentBulkError: 'Permanently removal of one or more selected websocket events failed.',
        addSuccess: 'WebSocket event added successfully.',
        editSuccess: 'WebSocket event edited successfully.',
    };

    autoIncrement = {
        removePermanentConfirm: (key?: string) => confirmDelete('auto increment', key),
        removePermanent: 'Auto Increment permanently removed.',
        removePermanentError: 'PermanentlyAuto Incremente removal operation failed.',
        editSuccess: 'Auto Increment edited successfully.',
    };

    constructor() {
    }
}
