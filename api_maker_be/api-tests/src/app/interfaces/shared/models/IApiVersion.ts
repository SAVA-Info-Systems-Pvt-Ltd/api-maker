import { ISeparateSandboxSettings } from '../../../../assets/schema-types/types';

/** A version of the code of an API (custom APIs, events, schedulers, utility classes, web socket events…). */
export interface IApiVersion {
    _id?: string;
    version: string; // suggest auto increment number, user can increment major, min, minor version from UI
    name: string; // user can give custom name to version.
    apiCodeStr: string;
    apiCodeStrJS?: string;
    apiCodeStrMap?: string;
    apiCodeStrTD?: string;
    isActive: boolean;

    preHooks?: IApiHook[];
    postHooks?: IApiHook[];

    // calculated Field
    apiCodeStrBack?: string;
    apiCodeStrJSHash?: string;
}

export interface IApiHook {
    _id?: string;
    name?: string;
    hookCode?: string;
    /** The language of the code of the hook : TypeScript when absent. */
    codeLanguage?: string;
    /** The runtime which runs the code (`node`, `bun`, `python`…) : the one of the settings of the sandboxes when absent. */
    codeRuntime?: string;
    hookCodeJS?: string;
    hookCodeMap?: string;
    isActive?: boolean;
    runOnNativeProcess?: boolean;

    /** Code will be executed on separate sandbox. */
    separateSandboxSettings?: ISeparateSandboxSettings;

    // calculated fields
    hookType: 'pre-hooks' | 'post-hooks';
    hookCodeJSHash?: string;

    groupNames?: string[];
}

export type IApiHook_P = Partial<IApiHook>;
export type IApiVersion_P = Partial<IApiVersion>;
