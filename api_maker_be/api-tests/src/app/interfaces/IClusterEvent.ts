import { EClusterEventTypes, EInternalRedisEventType } from '../enums/ERedisChannel';
import { EAMModelNames } from '../enums/shared/EAMModelNames';
import { EBackendType } from '../enums/shared/EBackendType';

export interface IClusterEvent {
    _id: string;
    beType: EBackendType;
    type: EClusterEventTypes;
    workerId: string;
    uniqueProcessId: string;
    data: IClusterEventData;
}

export interface IClusterEventData {
    uniqueServerId?: string;
    uniqueProcessId?: string;
    workerId?: string;
    serverName?: string;
    /** RESTART_TARGETED_PROCESSES : `uniqueServerId` whose processes must restart. */
    targetServerId?: string;
    /** RESTART_TARGETED_PROCESSES : single `uniqueProcessId` to restart. Empty means every process of the server. */
    targetProcessId?: string;

    /** REMOVE_SANDBOX_OF_ADMIN_USER / REFRESH_UTILITY_CLASSES / RESET_ANALYTICS_COUNTERS_OF_USER : the admin user. */
    adminId?: string;
    enableSeparateSandboxForThisClusterParam?: string;
    allowAllPackagesOfAdmin?: boolean;
    instanceId?: string;
}

export interface IInternalRedisEvent {
    beType: EBackendType;
    uniqueProcessId: string; // separate value for each process in one server.
    workerId: string;

    type: EInternalRedisEventType;
    collectionName?: EAMModelNames; // it will be * for => type: EInternalRedisEventType.FLUSH_ALL
    pattern?: string;
    data?: IInternalRedisEventData;
}

export interface IInternalRedisEventData {
    key: string;
    value?: string;
    ttl?: number;
}
