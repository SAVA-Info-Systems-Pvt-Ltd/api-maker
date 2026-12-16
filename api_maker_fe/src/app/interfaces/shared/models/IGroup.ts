import { IModelBase } from './IModelBase';

export interface IGroup extends IModelBase {
    name: string;
    apisRegex: IGroupModelApisRegex;
    fields: IGroupPermission<{
        [field_name: string]: IFieldPermissionProperties
    }>;
    queryParams: IGroupModelQueryParams;
    user: string; // _id of IUser

    // calculated properties
    queryParamsMap: IGroupModelQueryParamsMap;
    apiUsersCount?: number | null;
}

export type IGroup_P = Partial<IGroup>;
export type IGroup_S = { [Property in keyof IGroup_P]: 1 | -1 };

export interface IGroupModelApisRegex {
    allInstances: boolean;
    allDatabases: boolean;
    allCollections: boolean;
    allInstanceApis: boolean;
    allFields: boolean;
    allCustomApis: boolean;
    allSystemApis: boolean;
    allEvents: boolean;
    allSchedulers: boolean;
    allWebSocketEvents: boolean;
}

// change field name in IGroupModelQueryParamsMap also.
export interface IGroupModelQueryParams {
    instanceNames: string[];
    databaseNames: string[];
    collectionNames: string[];
    supportedApiNames: string[];
    fields: string[];
    customApiNames: string[];
    systemApiNames: string[];
    eventNames: string[];
    schedulerNames: string[];
    webSocketEventNames: string[];
}

// fields should be exactly same as IGroupModelQueryParams;
export interface IGroupModelQueryParamsMap {
    instanceNames: any;
    databaseNames: any;
    collectionNames: any;
    supportedApiNames: any;
    customApiNames: any;
    systemApiNames: any;
    eventNames: any;
    schedulerNames: any;
    webSocketEventNames: any;
}

export interface IGroupPermission<T> {
    [instanceName: string]: {
        [databaseName: string]: {
            [collectionName: string]: T;
        }
    };
}

export interface IFieldPermissionProperties {
    allowRead: boolean;
    allowWrite: boolean;
}
