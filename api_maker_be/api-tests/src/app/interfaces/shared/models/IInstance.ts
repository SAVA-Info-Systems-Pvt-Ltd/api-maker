import { EInstanceType } from '../../../enums/shared/EInstanceType';
import { IModelBase } from './IModelBase';
import { ISecret } from './ISecret';
import { IBaseParams } from '../../../../assets/schema-types/types';

export interface IInstance extends IModelBase {
    name: string;
    // label: string;
    type: EInstanceType;
    connectionString: string;
    connectionStringSandbox: string; // Used instead of connectionString when executed inside sandbox (isInsideSandbox). Falls back to connectionString when empty.
    maxPoolConnections: number; // maximum number of resources to create at any given time. (default=1)

    username: string;
    password: string;
    host: string;
    port: number;
    dbName: string;
    privilege: string;
    user: string; // _id of IUser
    isFromSaveInstance: boolean; // 'isFromSaveInstance' use to know that the request come from the 'save instance' button or 'test instance' button

    // dynamically added property
    secret: ISecret; // We need to set to avoid loading everything in testing mode. If value is there, we will not find in db to get default secret.
    preHookCount?: number;
    postHookCount?: number;
    connectionStringForTesting?: string;
}

export type IInstance_P = Partial<IInstance>;
export type IInstance_S = { [Property in keyof IInstance_P]: 1 | -1 };
