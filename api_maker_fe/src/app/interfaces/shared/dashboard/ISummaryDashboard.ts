export interface ISummaryDashboard {
    redisOverview: ISumDashRedisOverview;
    statistics: ISumDashStatistics;
    logInformation: ISumDashLogInformation;
}

export interface ISumDashRedisOverview {
    internalTotalRedisKeys: number;
    internalTotalRedisCatchAvailable: string;
    internalTotalUsedCatch: string;
    internalAvgLatency: number;

    externalTotalRedisKeys: number;
    externalTotalRedisCatchAvailable: string;
    externalTotalUsedCatch: string;
    externalAvgLatency: number;
}

export interface ISumDashStatistics {
    metric: number;
    error400: number;
    error500: number;
    catchHitCount: number;
    catchMissCount: number;
    totalCount: number;
    activeDBConnections: number;
    latency: {
        average: number;
        minimum: number;
        maximum: number;
    }
}

export interface ISumDashLogInformation {
    totalLogs: number;
    storage: string;
    indexCount: number;
    indexSize: string;
    dbName: string;
}
