export enum ERedisChannel {
    NODE_CACHE_EVENTS = 'NODE_CACHE_EVENTS',
    NODE_CACHE_EVENTS_WS = 'NODE_CACHE_EVENTS_WS',
    SCHEDULER_UPDATED = 'SCHEDULER_UPDATED',
    CLUSTER_EVENTS = 'CLUSTER_EVENTS',
    AM_NODE_INFORMATION = 'AM_NODE_INFORMATION', // Need separate channel so we can have accurate count of subscribers(nodes) and we can wait for their response.
}

export enum EClusterEventTypes {
    SAMPLE_EVENT = 'SAMPLE_EVENT',

    REMOVE_SANDBOX_OF_ADMIN_USER = 'REMOVE_SANDBOX_OF_ADMIN_USER',
    DESTROY_POOL_OF_INSTANCE = 'DESTROY_POOL_OF_INSTANCE',
    REFRESH_UTILITY_CLASSES = 'REFRESH_UTILITY_CLASSES',
    ROOT_SETTINGS_UPDATED = 'ROOT_SETTINGS_UPDATED',
    RESTART_ALL_PROCESSES = 'RESTART_ALL_PROCESSES',
    /**
     * Restart a targeted subset of the fleet : one process, or every process of one server.
     * Broadcast to everyone, acted on only by the processes matching `targetServerId` / `targetProcessId`.
     */
    RESTART_TARGETED_PROCESSES = 'RESTART_TARGETED_PROCESSES',
    /**
     * Analytics : drop the in memory metric buffers of one admin user on every process.
     * Published when a user is deleted, so the next flush cannot write their rollups back after
     * the documents have been removed from the database.
     */
    RESET_ANALYTICS_COUNTERS_OF_USER = 'RESET_ANALYTICS_COUNTERS_OF_USER',
}

export enum EInternalRedisEventType {
    FLUSH_ALL = 'FLUSH_ALL',
    REMOVE_COLLECTION_CACHE = 'REMOVE_COLLECTION_CACHE',
    REMOVE_KEY = 'REMOVE_KEY',
    REMOVE_DB_TOKEN_CACHE_OF_TABLE = 'REMOVE_DB_TOKEN_CACHE_OF_TABLE', // data.key = table key, see DBTokenCacheUtils.getTableKey

    ADD_KEY_WS = 'ADD_KEY_WS',
    UPDATE_TTL_WS = 'UPDATE_TTL_WS',
    REMOVE_KEYS_OF_PATTERN_WS = 'REMOVE_KEYS_OF_PATTERN_WS',
}

export interface IAMNodeInfoChannelReq {
    _id?: string; // this is dynamically generated eventId
    type?: EAMNodeInfoChannelTypes;
    data: IAMNodeInfoChannelReqData;
}

export interface IAMNodeInfoChannelReqData {
    userId: string;

    // ── SHARE_API_SAMPLES ──
    /** Which API the caller wants the in-memory request samples of. */
    category?: string;
    apiIdentity?: string;
}

export enum EAMNodeInfoChannelTypes {
    SHARE_NODE_INFORMATION_REQUEST = 'SHARE_NODE_INFORMATION_REQUEST',
    /** Analytics dashboard live tick : every process answers with its in memory counters + vitals. */
    SHARE_LIVE_ANALYTICS = 'SHARE_LIVE_ANALYTICS',
    /**
     * Analytics APIs tab : every process answers with the newest few request samples it happens to be
     * holding for one API. Samples live only in process memory, so the fleet's answer is the merge of
     * every worker's ring — there is nowhere else to read them from.
     */
    SHARE_API_SAMPLES = 'SHARE_API_SAMPLES',
    RUN_CODE_IN_SANDBOX_VIA_REDIS = 'RUN_CODE_IN_SANDBOX_VIA_REDIS', // ERedisChannel will be redis key of sandbox.

    // Below are per server based execution
    SHARE_NATIVE_PROCESS_LOGS = 'SHARE_NATIVE_PROCESS_LOGS',
    CLEAR_NATIVE_PROCESS_LOGS = 'CLEAR_NATIVE_PROCESS_LOGS',
    /** Size of the log file of one server, asked for before a download starts. */
    STAT_NATIVE_PROCESS_LOGS = 'STAT_NATIVE_PROCESS_LOGS',
    /** One byte range of the log file of one server, asked for repeatedly while a download streams. */
    READ_NATIVE_PROCESS_LOGS_CHUNK = 'READ_NATIVE_PROCESS_LOGS_CHUNK',
    DEPLOY_API_MAKER = 'DEPLOY_API_MAKER',

    /**
     * Docker dashboard. There is one Docker daemon per server and only a process on that server can
     * reach it, so every docker operation is addressed to one process per server.
     */
    DOCKER_SNAPSHOT = 'DOCKER_SNAPSHOT',
    DOCKER_CONTAINER_ACTION = 'DOCKER_CONTAINER_ACTION',
    DOCKER_CONTAINER_LOGS = 'DOCKER_CONTAINER_LOGS',
    DOCKER_PRUNE = 'DOCKER_PRUNE',
    DOCKER_RESOURCE_ACTION = 'DOCKER_RESOURCE_ACTION',
    DOCKER_INSPECT = 'DOCKER_INSPECT',
}
