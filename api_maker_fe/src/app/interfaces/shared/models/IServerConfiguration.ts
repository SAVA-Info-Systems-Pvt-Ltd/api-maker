/**
 * The settings of the `am` block on the page Deployment settings, which every server reads when it starts : what
 * `GET /api/sites/root-user-settings/server-configuration` answers.
 */

/** The kind of value of a setting (`am-settings/src/catalog.json`). */
export type TServerSettingKind = 'text' | 'path' | 'integer' | 'number' | 'boolean' | 'secret'
    | 'cron' | 'timezone' | 'enum' | 'redisNodes' | 'audience';

/** The layer a value comes from, on a server. */
export type TServerSettingOrigin = 'default' | 'file' | 'configured' | 'envFile' | 'environment' | 'commandLine';

export interface IServerSettingGroup {
    key: string;
    label: string;
    icon: string;
    description: string;
}

export interface IServerSetting {
    /** Its path in the `am` block : `sandbox.sandboxReqTimeout`. */
    path: string;
    group: string;
    label: string;
    type: TServerSettingKind;
    default: any;
    defaultText?: string;
    min?: number;
    max?: number;
    unit?: string;
    options?: string[];
    secret: boolean;
    /** An empty value is refused : the settings can not be used without one. */
    required?: boolean;
    /** `server` : each server has its own value in its .env file more often than not. */
    scope: 'server' | 'installation';
    level: 'basic' | 'advanced';
    /** Not on the page : its default applies, or what the .env file of each server says. */
    hidden?: boolean;
    description: string;
    notes?: string[];
    aliases?: string[];
    example?: string;
}

export interface IServerEnvironmentVariable {
    name: string;
    label: string;
    /** The .env file or the environment of the process : what the environment of the process only has is not shown. */
    readFrom: 'env';
    default?: string;
    defaultText?: string;
    example?: string;
    secret: boolean;
    aliases?: string[];
    description: string;
}

export interface IServerSettingsCatalog {
    groups: IServerSettingGroup[];
    settings: IServerSetting[];
    environment: IServerEnvironmentVariable[];
}

/** One setting as one server has it. A secret has no value, only whether it is set. */
export interface IServerSettingOnServer {
    path: string;
    origin: TServerSettingOrigin;
    set: boolean;
    value?: any;
    /** With the values asked about (saved, or a change not saved yet) : whether a restart changes it. */
    pending?: boolean;
    nextOrigin?: TServerSettingOrigin;
    nextValue?: any;
}

export interface IServerEnvironmentOnServer {
    name: string;
    set: boolean;
    value?: string;
    from?: 'envFile' | 'environment' | 'commandLine';
}

/** What one server says about its configuration. */
export interface IServerConfigurationReport {
    serverId: string;
    serverName: string;
    address: string;
    version: string;
    startedAt: number;
    process: string;
    appRoot: string;
    envPath: string | null;
    settingsPath: string | null;
    configuredCount: number;
    /** Why the server started without the settings of this page. */
    refused: string[];
    /** Whether the values asked about were checked : `problems` says why not. */
    checked: boolean;
    problems: string[];
    settings: IServerSettingOnServer[];
    environment: IServerEnvironmentOnServer[];
    error?: string;
}

export interface IServerConfigurationValue {
    path: string;
    value: any;
}

export interface IServerConfigurationChange {
    path: string;
    before: any;
    after: any;
}

export interface IServerConfigurationHistoryEntry {
    at: string | number | Date;
    by: string;
    changes: IServerConfigurationChange[];
}

export interface IServerConfiguration {
    catalog: IServerSettingsCatalog;
    values: IServerConfigurationValue[];
    updatedAt?: string | number | Date | null;
    updatedBy?: string | null;
    history: IServerConfigurationHistoryEntry[];
    servers: IServerConfigurationReport[];
    thisServer: string;
}

export interface IServerConfigurationCheck {
    problems: string[];
    servers: IServerConfigurationReport[];
}

export interface IServerConfigurationFile {
    format: 'api-maker-server-configuration';
    version: number;
    exportedAt?: string;
    apiMakerVersion?: string;
    settings: Record<string, any>;
    secrets?: { paths: string[]; sealed: Record<string, any> };
}

export interface IServerConfigurationImport {
    values: IServerConfigurationValue[];
    ignored: { path: string; reason: string }[];
}
