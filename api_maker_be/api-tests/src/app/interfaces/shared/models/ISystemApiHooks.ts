import { EAPIId } from '../../../enums/shared/EAPIId';
import { IModelBase } from './IModelBase';
import { IApiHook } from './IApiVersion';

export interface ISystemApiHooks extends IModelBase {
    apiId?: EAPIId;
    preHooks?: IApiHook[];
    postHooks?: IApiHook[];
    user: string; // _id of IUser
}

export type ISystemApiHooks_P = Partial<ISystemApiHooks>;
export type ISystemApiHooks_S = { [Property in keyof ISystemApiHooks_P]: 1 | -1 };
