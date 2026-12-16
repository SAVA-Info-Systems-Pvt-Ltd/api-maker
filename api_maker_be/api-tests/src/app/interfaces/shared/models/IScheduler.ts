import { ESchedulerInterval } from '../../../enums/shared/ESchedulerInterval';
import { ESchedulerRunOn } from '../../../enums/shared/ESchedulerRunOn';
import { IModelBase } from './IModelBase';
import { IApiVersion } from './IApiVersion';

export interface IScheduler extends IModelBase {
    name: string;
    // label: string;
    // timeInterval: ESchedulerInterval;
    // customInterval: string;
    intervalArr: IIntervalArr[];
    schedulerCode: string; // monaco editor code will be in this.
    /** The language of the code (`typescript`, `python`, `php`, `csharp`, `go`, `rust`, `java`, `kotlin`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `python`…) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    schedulerCodeJS: string; // JS code transpiled from TS
    schedulerCodeMap: string;
    user: string; // _id of IUser
    isActive: boolean; // if true it will run in background, if false it will not run in background.
    runOnNativeProcess: boolean; // if true it will run on native process instead of sandbox.
    isRunning: boolean; // true = if running by any node server, false = if not running by any instance.
    isDevUserItem: boolean; // true = if it is created inside dev user.
    schedulerTimeoutInMinutes: number; // System will allow maximum this much of time to scheduler to complete it's operation.
    /** Where it runs : one server (the default), every server once, or every runner of every server. */
    runOn?: ESchedulerRunOn;

    versions: IApiVersion[];
    saveResponseInLog: boolean;
    schedulerCodeJSHash: string; // $$$$_cache_main_function_in_exec
}

export type IScheduler_P = Partial<IScheduler>;
export type IScheduler_S = { [Property in keyof IScheduler_P]: 1 | -1 };

export interface IIntervalArr {
    timeInterval: ESchedulerInterval;
    timeZone: string;
    customInterval: string;
    active: boolean;

    // non db properties;
    id: number;
}
