import { IModelBase } from './IModelBase';

export interface IAdminDashboards extends IModelBase {
    errorCount400Normal?: number;
    errorCount401Normal?: number;
    errorCount403Normal?: number;
    errorCount404Normal?: number;
    errorCount500Normal?: number;
    successCount200Normal?: number;
    successCount201Normal?: number;

    errorCount400Cache?: number;
    errorCount401Cache?: number;
    errorCount403Cache?: number;
    errorCount404Cache?: number;
    errorCount500Cache?: number;
    successCount200Cache?: number;
    successCount201Cache?: number;

    minLatencyOfNormalSuccessApi?: number;
    minLatencyOfNormalErrorApi?: number;
    minLatencyOfCacheSuccessApi?: number;
    minLatencyOfCacheErrorApi?: number;

    avgLatencyOfNormalSuccessApi?: number;
    avgLatencyOfNormalErrorApi?: number;
    avgLatencyOfCacheSuccessApi?: number;
    avgLatencyOfCacheErrorApi?: number;

    maxLatencyOfNormalSuccessApi?: number;
    maxLatencyOfNormalErrorApi?: number;
    maxLatencyOfCacheSuccessApi?: number;
    maxLatencyOfCacheErrorApi?: number;

    user: string; // _id of IUser

    // calculated fields;
    apiTotalCountNormal?: number; // (errorCount400Normal + errorCount401Normal + errorCount403Normal + errorCount404Normal + errorCount500Normal + successCount200Normal + successCount201Normal)
    apiTotalCountCache?: number; // (errorCount400Cache + errorCount401Cache + errorCount403Cache + errorCount404Cache + errorCount500Cache + successCount200Cache + successCount201Cache)
    apiTotalCount?: number; // (apiTotalCountNormal + apiTotalCountCache) success/error any type of API hit count.
    normalSuccessCount?: number; // successCount200Normal + successCount201Normal
    normalMissCount?: number; // errorCount400Normal + errorCount401Normal + errorCount403Normal + errorCount404Normal + errorCount500Normal
    cacheSuccessCount?: number; // successCount200Cache + successCount201Cache
    cacheMissCount?: number; // errorCount400Cache + errorCount401Cache + errorCount403Cache + errorCount404Cache + errorCount500Cache
    minLatencyOfAllApi?: number; // Min(minLatencyOfNormalSuccessApi, minLatencyOfNormalErrorApi, minLatencyOfCacheSuccessApi, minLatencyOfCacheErrorApi)
    avgLatencyOfAllApi?: number; // (avgLatencyOfNormalSuccessApi + avgLatencyOfNormalErrorApi + avgLatencyOfCacheSuccessApi + avgLatencyOfCacheErrorApi) / 4
    maxLatencyOfAllApi?: number; // Max(maxLatencyOfNormalSuccessApi, maxLatencyOfNormalErrorApi, maxLatencyOfCacheSuccessApi, maxLatencyOfCacheErrorApi)
}

export type IAdminDashboards_P = Partial<IAdminDashboards>;
export type IAdminDashboards_S = { [Property in keyof IAdminDashboards_P]: 1 | -1 };
