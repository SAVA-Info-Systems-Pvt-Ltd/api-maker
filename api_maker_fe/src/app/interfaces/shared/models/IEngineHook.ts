import { IHookAllowedIP } from './IDeploymentHooks';
import { IModelBase } from './IModelBase';

/** A webhook which upgrades or downgrades the engine (`sites/engine_hooks.rs` of the server). It is never in git. */
export interface IEngineHook extends IModelBase {
    name: string;
    hookUrl: string;
    hookAccessToken: string;
    /** Sent once, never answered : it can only be replaced. */
    hookSecret: string;
    allowedIPs: IHookAllowedIP[];
    /** Whether the webhook may install a version older than the one which runs. */
    allowDowngrade: boolean;
    user: string; // _id of IUser
}

/** What a call of a webhook became. */
export type TEngineHookCallState = 'CHECKED' | 'REFUSED' | 'UNCHANGED' | 'RUNNING' | 'RESTARTING' | 'INSTALLED' | 'DONE' | 'FAILED';

/** One call of a webhook, refused ones too. */
export interface IEngineHookCall {
    deployId: string;
    at: number;
    finishedAt?: number;
    /** The address the call came from. */
    caller: string;
    /** The version the caller asked for : a version, or `latest`. */
    asked?: string;
    /** The exact version that is. */
    version?: string;
    /** The version which ran. */
    from?: string;
    direction?: 'UPGRADE' | 'DOWNGRADE' | 'NONE';
    state: TEngineHookCallState;
    message: string;
}

export type IEngineHook_P = Partial<IEngineHook>;
