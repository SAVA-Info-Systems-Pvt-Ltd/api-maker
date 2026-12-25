import { IModelBase } from './IModelBase';

export interface IProcessInitializer extends IModelBase {
    name: string;
    processInitializerCode: string; // monaco editor code will be in this.
    processInitializerCodeJS: string; // JS code converted from TS will be in this.
    processInitializerCodeMap: string; // JS code converted from TS will be in this.
    /** The language of the code (`typescript`, `javascript`) : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `deno`) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    processInitializerTimeoutInMinutes: number;
    order: number; // Order in which script will be executed.

    user: string; // _id of IUser
    active: boolean;
}

export type IProcessInitializer_P = Partial<IProcessInitializer>;
export type IProcessInitializer_S = { [Property in keyof IProcessInitializer_P]: 1 | -1 };
