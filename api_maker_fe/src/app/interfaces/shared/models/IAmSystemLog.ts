import { EAmSystemLogType } from '../../../enums/shared/EAmSystemLogType';
import { IModelBase } from './IModelBase';

export interface IAmSystemLog extends IModelBase {
    systemLogType: EAmSystemLogType;

    // It can be success of anything
    successOfImageBuild: boolean;
    logStr: string;
    errorStr: string;
    user: string; // _id of IUser
}

export type IAmSystemLog_P = Partial<IAmSystemLog>;
export type IAmSystemLog_S = { [Property in keyof IAmSystemLog_P]: 1 | -1 };
