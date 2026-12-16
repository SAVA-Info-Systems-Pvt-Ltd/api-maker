import { ITriggerOnApi } from './IAmEvent';
import { IModelBase } from './IModelBase';
import { IApiVersion } from './IApiVersion';

export interface IWebSocketEvents extends IModelBase, ITriggerOnApi {
    name: string;
    runOnNativeProcess: boolean;
    user: string; // _id of IUser

    /**
     * Names of the IAuthProvider the client can register for this event with. The token of any one of them is
     * enough, so a connection which validated the token of any of these providers can register.
     * When it is empty the first auth provider of the user is used.
     */
    authProviders?: string[];

    // NOTE : If adding new property for UI only, make sure it is deleted from git in removeWebSocketEventProps
    // calculated property
    id?: string; // used in group saving. // user friendly id
    idGit?: string; // this will be file name in git.

    text?: string;
    nameUI?: string;
    categoryUI?: string;
    instanceNameUI?: string;
    apiNameUI?: string;
    canUserConnectViaWSCode?: string;
    canUserConnectViaWSCodeJS?: string;
    canUserConnectViaWSCodeMap?: string;
    treeValueObj?: any;

    versions: IApiVersion[];
    saveResponseInLog: boolean;

    // calculated properties for running
    canUserConnectViaWSCodeJSHash?: string;
}

export type IWebSocketEvents_P = Partial<IWebSocketEvents>;
export type IWebSocketEvents_S = { [Property in keyof IWebSocketEvents_P]: 1 | -1 };

export interface ICanUserConnectViaWSCodeResp {
    canConnect: boolean;
    errorText: string;
}
