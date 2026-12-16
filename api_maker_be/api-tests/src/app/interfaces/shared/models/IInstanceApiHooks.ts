import { EAPIId } from '../../../enums/shared/EAPIId';
import { IModelBase } from './IModelBase';
import { IApiHook } from './IApiVersion';

export interface IInstanceApiHooks extends IModelBase {
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    apiId?: EAPIId;

    preHooks?: IApiHook[];
    postHooks?: IApiHook[];

    user: string; // _id of IUser
}

export type IInstanceApiHooks_P = Partial<IInstanceApiHooks>;
export type IInstanceApiHooks_S = { [Property in keyof IInstanceApiHooks_P]: 1 | -1 };
