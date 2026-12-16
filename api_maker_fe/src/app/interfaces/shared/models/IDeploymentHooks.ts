import { IModelBase } from './IModelBase';

/** A deployment hook (`sites/deploy.rs` of the server) : an address which pulls the branch of this project. */
export interface IDeploymentHooks extends IModelBase {
    hookUrl: string;
    hookAccessToken: string;
    hookSecret: string;
    allowedIPs: IHookAllowedIP[];
    user: string; // _id of IUser
    active?: boolean;

    // calculated properties
    recentIps: IHookRecentHit[]; // It will show recent IPs of 10 hits
    deploymentUrl?: string;
}

export interface IHookAllowedIP {
    _id: string;
    hookAllowedIP: string;
}

export interface IHookRecentHit {
    _id: string;
    time: Date;
    hitReceivedFromIP: string;

    // calculated properties
    timeUI?: string;
}

export type IDeploymentHooks_P = Partial<IDeploymentHooks>;
export type IDeploymentHooks_S = { [Property in keyof IDeploymentHooks_P]: 1 | -1 };
