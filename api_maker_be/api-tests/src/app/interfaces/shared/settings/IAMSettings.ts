import { SignOptions } from 'jsonwebtoken';

/** The `am` block of the settings of the server under test. The web sockets are on its port. */
export interface IAMSettings {
    version: string; // API Maker version // Used to display API Maker version in dashboard.
    serverName: string;
    port: number;
    BE_HOST_PORT: string;
    logFilePath: string;
    mongo_db_connection: string;
    logs: Logs;
    redisInternal: RedisInternal;
    passCommunication: string; // decrypts what is sent outside the encrypted channel of the admin panel (tests, Local Run).
    passJWT: string; // it is used to generate JWT tokens
    passDBEncryptDecrypt: string; // used for encrypt/decrypt of db data.
    importDefaultUsers: string;
    compressThreshold: number;
    bodyLimit: number; // largest body which is kept in memory (JSON, text, a form without files).
    uploadLimit?: number; // largest form with files (multipart) : its files are written to the uploads folder as they arrive.
    uploadMaxFiles?: number; // most files of one form.
    bodyMemoryLimit?: number; // memory of all the bodies which are read at the same time. 0 : no limit.
    maxConnections?: number; // most open connections of a server. 0 : as many as its open files allow.
    nodeJsCompatibleTokens?: boolean; // tokens of the admin panel written as a Node.js backend reads them.
    sandbox: Sandbox;
    defaultCreation: IDefaultCreation;
    cron_job_time_zone: string;
    maximum_test_user_count: number;
    jwtOptions: JWTSignOptionsAM;
    feTransferDataValidityInSecondsDefault: number;
    refreshTokenValidForS: number;
    redisExternal: IRedisExternal;
    dbTokenCache?: IDBTokenCacheSettings;
    db: Db;
    uploadedFileCleaningSchedulerCron: string;
    uploadedFileRemoveOlderThanThisTimeInSeconds: number;

    // calculated properties
    allowedOriginsMap: Map<string, boolean>;
}

export type IAMSettings_P = Partial<IAMSettings>;

// export type JWTSignOptionsAM = (Omit<SignOptions, 'expiresIn'>) & { expiresIn: number };
export type JWTSignOptionsAM = SignOptions & { expiresIn: number; };

export interface Logs {
    enableLogs: boolean;
    mongo_db_connection_logs: string;
    logRemoveSchedulerInterval: string;
    maxLogsCount: number;
}

export interface NodesEntity {
    port: number;
    host: string;
    pass: string;
}

export interface Sandbox {
    imageName: ImageName;
    sandboxReqTimeout: number;
    sandboxCountForAdmin: number;
    sandboxMaxOldSpaceMB: number;
    removeSandboxInactiveSinceMinutes: number;
    codeInServer?: boolean;
}

export interface IDefaultCreation {
    apiUserPass: string;
}

export interface ImageName {
    sandboxNode: string;
}

export interface RedisInternal {
    nodes?: NodesEntity[];
    redisValueExpireInSeconds: number;
    maxCharsResToCache: number;
    maxCharsToStoreInConsoleLogs?: number;
}

export interface IRedisExternal {
    nodes?: NodesEntity[];
    redisValueExpireInSeconds: number;
    maxCharsResToCache: number;
}

/**
 * Users table rows behind 'x-am-user-authorization' tokens are kept in memory for a while, so API calls do not read
 * that table on every call. See DBTokenCacheUtils.
 */
export interface IDBTokenCacheSettings {
    ttlSeconds?: number; // Default: 60. 0 reads the users table on every call.
    maxEntries?: number; // Default: 100000 per process. The least recently used lookup is dropped beyond it.
}

export interface Db {
    common: Common;
    mongo: Mongo;
}

export interface Common {
    cleanPoolInMinutes: number;
}

export interface Mongo {
    default_port: number;
    admin_db_name: string;
    default_first_collection_name: string;
}

export enum EIAMSettings {
    'am.port' = 'am.port',
    'am.serverName' = 'am.serverName',
}

export enum EEnv {
    uniqueServerId = 'uniqueServerId',
    workerId = 'workerId',
    isMaster = 'isMaster',
    uniqueProcessId = 'uniqueProcessId',
    logFilePath = 'logFilePath', // path of process log file

    // PACKAGE_JSON = 'PACKAGE_JSON',
    // RUN_COMMAND = 'RUN_COMMAND',
    // HOST_IP_ADDRESS_LIST = 'HOST_IP_ADDRESS_LIST',
    // TOKEN = 'TOKEN',
    // AM_BE_PORT = 'AM_BE_PORT',
    // AM_BE_HOST = 'AM_BE_HOST',
    PARENT_PROCESS_HOST_PORT = 'PARENT_PROCESS_HOST_PORT',
    BE_TYPE = 'BE_TYPE',
    BE_HOST_PORT = 'BE_HOST_PORT',
    IS_INSIDE_SANDBOX = 'IS_INSIDE_SANDBOX',
    REFRESH_TOKEN_VALID_FOR_SECONDS = 'REFRESH_TOKEN_VALID_FOR_SECONDS',

    // used for testing
    ACCESS_TOKEN = 'ACCESS_TOKEN',
    LD_LIBRARY_PATH = 'LD_LIBRARY_PATH',
    NODE_OPTIONS = 'NODE_OPTIONS',
}
