// It is also there in sandbox
import { EInstanceType } from '../../../enums/shared/EInstanceType';

/** What one server of the installation says it is. Every server runs one process of API Maker, which uses the processors of its machine. */
export interface IDetailedSystemInfoObject {
    /** What tells the server from the others : `uniqueServerId` of its settings, else the name of its machine and its port. */
    serverId?: string;
    /** `serverName` of its settings, else the name of its machine. */
    serverName?: string;
    /** The name of the machine itself. */
    machineName?: string;
    /** The threads the process works with : the processors of its machine. */
    threads?: number;
    /** When the process started, epoch millis. */
    startedAt?: number;
    /** How long the process runs. */
    processUpTime?: string;
    /** What the server is built of : `Rust : the server 0.1.0`. */
    runtime?: string;
    /** What runs the code of each language in the sandboxes of this server, as far as a runner of it started. */
    sandboxRuntimes?: { language: string, runtime: string }[];
    cpuModel?: string;
    version?: string;
    uniqueServerId?: string;
    /** The id of this run of the process : another one after a restart. */
    uniqueProcessId?: string;
    platform?: 'aix' | 'darwin' | 'freebsd' | 'linux' | 'openbsd' | 'sunos' | 'win32';
    osType?: string;
    osRelease?: string;
    osVersion?: string;
    hostName?: string;
    beHostPort?: string; // value of BE_HOST_PORT from .env file
    homeDir?: string;
    tempDir?: string;
    countCPUs?: string;
    freeMemory?: string;
    totalMemory?: string;
    freeMemoryMB?: number; // raw numeric MB, for charting
    totalMemoryMB?: number; // raw numeric MB, for charting
    usedMemoryMB?: number; // OS used = total - free, MB, for charting
    // Swap / page-file usage in MB. null when the platform exposes no cheap sync source. // for charting
    swapTotalMB?: number;
    swapUsedMB?: number;
    upTime?: string;
    memory?: IMemoryUsage;
    dbConnections?: IDBConnectionsInfo[];
    usefulEnv?: {
        envPath?: string;
        logFilePath?: string;
        sandbox__sandboxMaxOldSpaceMB?: number;

        // Logs
        logs__enable?: boolean;
        logs__logRemoveSchedulerInterval?: string;
        logs__maxLogsCount?: number;

        // External Redis
        externalResiProvided?: boolean;
        redisExternal__redisValueExpireInSeconds?: number;
        redisExternal__maxCharsResToCache?: number;

        // JWT Token settings
        jwtOptions__expiresIn?: number;
        jwtOptions__issuer?: string;

        feTransferDataValidityInSecondsDefault?: number;
        refreshTokenValidForS?: number;
        compressThreshold?: number;
        bodyLimit?: number;
        cron_job_time_zone?: string;
        maximum_test_user_count?: number;
        uploadedFileCleaningSchedulerCron?: string;
        uploadedFileRemoveOlderThanThisTimeInSeconds?: number;
        redisInternal__maxCharsToStoreInConsoleLogs?: number;
    }

    // calculated property
    name?: string;
}

// It is also there in sandbox
export interface IMemoryUsage {
    rss?: string;
    heapTotal?: string;
    heapUsed?: string;
    external?: string; // ejs gives error for this so use externalUsage
    externalUsage?: string;
    // raw numeric MB, for charting
    rssMB?: number;
    heapTotalMB?: number;
    heapUsedMB?: number;
    externalMB?: number;
}

export interface IDBConnectionsInfo {
    type: EInstanceType;
    instanceName: string;
    databaseName: string;
    cAvailable: number;
    cMax: number;
    cShared: number;
}
