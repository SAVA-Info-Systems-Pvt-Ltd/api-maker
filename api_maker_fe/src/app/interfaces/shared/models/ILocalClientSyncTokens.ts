import { IModelBase } from './IModelBase';

export interface ILocalClientSyncTokens extends IModelBase {
    syncToken: string;
}

export type ILocalClientSyncTokens_P = Partial<ILocalClientSyncTokens>;
export type ILocalClientSyncTokens_S = { [Property in keyof ILocalClientSyncTokens_P]: 1 | -1 };
