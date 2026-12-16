import { IModelBase } from './IModelBase';
import { IApiHook } from './IApiVersion';

export interface ICollectionHooks extends IModelBase {
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;

    preHooks?: IApiHook[];
    postHooks?: IApiHook[];

    user: string; // _id of IUser
}

export type ICollectionHooks_P = Partial<ICollectionHooks>;
export type ICollectionHooks_S = { [Property in keyof ICollectionHooks_P]: 1 | -1 };
