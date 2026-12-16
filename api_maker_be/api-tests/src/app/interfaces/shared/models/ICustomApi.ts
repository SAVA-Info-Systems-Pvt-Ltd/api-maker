import { ICustomApiSettingsTypes } from '../../../../assets/schema-types/types';
import { IAmEventListener } from './IAmEvent';
import { IInstanceApiHooks } from './IInstanceApiHooks';
import { IModelBase } from './IModelBase';
import { IScheduler } from './IScheduler';
import { ISystemApiHooks } from './ISystemApiHooks';
import { IApiVersion } from './IApiVersion';
import { IUtilityClasses } from './IUtilityClasses';

export interface ICustomApi extends IModelBase, ICustomApiSettingsTypes {
    functionBasicInfo: string; // monaco editor BasicInfo will be in this.

    functionCode: string; // monaco editor code will be in this.
    /** The language of the code (`typescript`, `python`, `php`, `csharp`, `go`, `rust`, `java`, `kotlin`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `python`…) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    functionCodeJS: string; // JS code converted from TS will be in this.
    functionCodeMap: string; // JS code converted from TS will be in this.

    user: string; // _id of IUser
    apiDocs: string;

    versions: IApiVersion[];
    saveResponseInLog: boolean;

    // calculated non db properties
    functionBasicInfoJS: string; // JS code converted from TS will be in this.
    functionBasicInfoMap: string;
    runOnNativeProcess: boolean;

    // calculated non db auth properties
    hasAmAuth?: boolean;
    isPublic?: boolean;
    noAccess?: boolean;
    hasAmDBAuth?: boolean;
    hasAwsAuth?: boolean;
    hasAzureAuth?: boolean;
    hasGoogleAuth?: boolean;
    hasCustomAuth?: boolean;
    pathAndRequestMethod?: string;
    hasReqBodySchema?: boolean;
    hasReqQueryParametersSchema?: boolean;
    hasSeparateSandboxSettings?: string;
    functionCodeJSHash?: string; // $$$$_cache_main_function_in_exec

    authTokenInfo?: string; // Used to provide
}

export type ICustomApi_P = Partial<ICustomApi>;
export type ICustomApi_S = { [Property in keyof ICustomApi_P]: 1 | -1 };

export type IVersionSupportedModel = ICustomApi | IAmEventListener | IUtilityClasses | IScheduler;
export type IHooksSupportedModel = IApiVersion | ISystemApiHooks | IInstanceApiHooks;
