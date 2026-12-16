import { EAPICategory } from '../../../enums/shared/EAPICategory';
import { IModelBase } from './IModelBase';
import { IApiVersion } from './IApiVersion';

export interface IAmEvent extends IModelBase {
    name?: string;

    isAutomaticallyTriggerOnApiHit?: boolean;
    triggerOnApis?: ITriggerOnApi[];

    eventListeners: IAmEventListener[];
    user: string; // _id of IUser
    saveResponseInLog: boolean;

    // calculated property for k tree
    text?: string;
}

export type IAmEvent_P = Partial<IAmEvent>;
export type IAmEvent_S = { [Property in keyof IAmEvent_P]: 1 | -1 };

export interface IAmEventListener {
    _id?: string; // it will be available when saved to database.
    name?: string;
    eventListenerTimeoutInMinutes?: number; // System will allow maximum this much of time to event listener to complete it's operation.
    apiCodeStr?: string;
    /** The language of the code (`typescript`, `python`, `php`, `csharp`, `go`, `rust`, `java`, `kotlin`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `python`…) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    apiCodeStrJS?: string;
    apiCodeStrMap?: string;
    versions?: IApiVersion[];
    runOnNativeProcess?: boolean;

    // non db properties;
    id: number;
    apiCodeStrJSHash?: string;
}

export type IAmEventListener_P = Partial<IAmEventListener>;
export type IAmEventListener_S = { [Property in keyof IAmEventListener_P]: 1 | -1 };

export interface ITriggerOnApi {
    _id?: string;
    apiCategory: EAPICategory;

    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    instanceApiName?: string;

    customApiName?: string;

    systemApiName?: string;

    // calculated properties
    nameUI?: string;
}

export type ITriggerOnApi_P = Partial<ITriggerOnApi>;
export type ITriggerOnApi_S = { [Property in keyof ITriggerOnApi_P]: 1 | -1 };
