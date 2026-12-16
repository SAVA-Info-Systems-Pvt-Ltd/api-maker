import { IInstanceApiSettingsTypes } from '../../../../assets/schema-types/types';
import { EAPIId } from '../../../enums/shared/EAPIId';
import { IModelBase } from './IModelBase';

export interface IInstanceApiSettings extends IModelBase, IInstanceApiSettingsTypes {
    // instance?: IInstance;
    // instanceOriginal?: IInstance;
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string; // __DATABASE_SETTINGS__ for database settings.
    apiId?: EAPIId; // __COLLECTION_SETTINGS__ for collection settings.

    instanceApiSettingCode?: string; // monaco editor code will be in this.

    // preHooks?: IApiHook[];
    // postHooks?: IApiHook[];

    user: string; // _id of IUser

    // calculated fields and not saved in db.
    instanceApiSettingCodeJS?: string; // JS code converted from TS will be in this.
    instanceApiSettingCodeMap?: string;
    hasApiSpecificSettings?: boolean; // it is used for setting headers for token apis.
}

export type IInstanceApiSettings_P = Partial<IInstanceApiSettings>;
export type IInstanceApiSettings_S = { [Property in keyof IInstanceApiSettings_P]: 1 | -1 };
