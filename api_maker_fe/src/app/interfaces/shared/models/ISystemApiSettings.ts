import { ISystemApiSettingsTypes } from '../../../../assets/schema-types/types';
import { EAPIId } from '../../../enums/shared/EAPIId';
import { IModelBase } from './IModelBase';

export interface ISystemApiSettings extends IModelBase, ISystemApiSettingsTypes {
    apiId?: EAPIId;
    sysApiSettingCode?: string; // monaco editor code will be in this.
    user: string; // _id of IUser

    // calculated properties
    hideEnableCachingCheckbox?: true; // it is coming from backend and when it is true, hide checkbox of caching in UI
    sysApiSettingCodeJS?: string; // JS code converted from TS will be in this.
    sysApiSettingCodeMap?: string;
}

export type ISystemApiSettings_P = Partial<ISystemApiSettings>;
export type ISystemApiSettings_S = { [Property in keyof ISystemApiSettings_P]: 1 | -1 };
