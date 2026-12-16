import { IModelBase } from './IModelBase';
import { IApiHook } from './IApiVersion';

export interface IDatabaseHooks extends IModelBase {
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName?: string;
    databaseName?: string;

    preHooks?: IApiHook[];
    postHooks?: IApiHook[];

    user: string; // _id of IUser
}

export type IDatabaseHooks_P = Partial<IDatabaseHooks>;
export type IDatabaseHooks_S = { [Property in keyof IDatabaseHooks_P]: 1 | -1 };
