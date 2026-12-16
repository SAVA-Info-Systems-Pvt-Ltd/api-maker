import { EAPICategory } from '../../../enums/shared/EAPICategory';
import { ISupportedAPI } from '../pages/api-list/ISupportedAPI';
import { IGroup } from './IGroup';
import { IModelBase } from './IModelBase';

export interface IApiUser extends IModelBase {
    name: string;
    username: string;
    password: string;
    enablePasswordPath: boolean;
    apiUserPasswordPath: string;
    apiUserPasswordChangedAt: Date;
    groupNames: string[];
    user: string; // _id of IUser

    // calculated properties
    apiUserId?: string;
    time?: Date;
    isPrvTknReq?: boolean; // is private token request
    apiCategory?: EAPICategory;
    api?: ISupportedAPI;
    adminUserId?: string;
    apiPath?: string;
    headers?: any;
    groupsDB: IGroup[];
    groupNameMap: any;

    // testing properties
    isTestUser?: boolean;
    groupsDataSource?: any; // IAuthTokenAzureAD -> groupsDataSource field will hold db user value.
    expiresIn?: number; // used for JWT Token
}

export type IApiUser_P = Partial<IApiUser>;
export type IApiUser_S = { [Property in keyof IApiUser_P]: 1 | -1 };
