import { IModelBase } from './IModelBase';
import { IApiHook } from './IApiVersion';

export interface IInstanceHooks extends IModelBase {
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName?: string;

    preHooks?: IApiHook[];
    postHooks?: IApiHook[];

    user: string; // _id of IUser
}

export type IInstanceHooks_P = Partial<IInstanceHooks>;
export type IInstanceHooks_S = { [Property in keyof IInstanceHooks_P]: 1 | -1 };
