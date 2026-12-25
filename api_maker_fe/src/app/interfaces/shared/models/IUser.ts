import { ISandboxEnvironments, ISandboxFunctions, ISandboxResources, ISandboxServerSettings } from './ISandbox';
import { EUserType } from '../../../enums/shared/EUserType';
import { EGitSyncType } from '../../../enums/shared/git/EGitSyncType';
import { IModelBase } from './IModelBase';
import { IMfaChallengeResponse, IUserMfa } from './IMfa';

export interface IUser extends IModelBase, IUserCommon {
    name: string;
    email: string;
    password: string;
    apiPath: string;
    userType: EUserType;
    settings: IUserSettings;
    gitUrlWithCredentials: string; // git repository url with username & pass
    gitCommitUserEmail: string; // this email will be used in git commits.
    gitBranch: string; // default branch of user.
    gitBranchLastPull: string;
    executedMigrationScripts: any; // map of name -> boolean
    mfa: IUserMfa; // authenticator secret + recovery code hashes. Never leaves the backend as-is.
    productTour?: any; // what the person did of the product tour (ITourState). Written by the routes of the tour only.
    mustChangePassword?: boolean; // the person still has the first password of its server (an image of API Maker : the ID of the instance, used once). Its sign in says so : the panel asks for a password of its own before anything else. Written by API Maker only.

    user: string; // _id of IUser

    // non db fields
    commitMessage?: string;
    commitItems?: EGitSyncType[];
    oldAdminUserOfGitFS?: IUser;
    skipDefaultCreation?: boolean; // if it is true, it will not create default items after user creation. Used and required in git pull
    insertDefaultData?: boolean; // on creation : false leaves out the sample data (8 custom APIs, a utility class, a WebSocket event, an auth provider ; sample tables come with the Database Installer). The default secret, group and API user are made either way. Absent means true.
    gitUrlWithCredentialsDecrypted?: string; // it is decrypted value for internal use.
    captchaKey?: string;
    captcha?: string;
}

export type IUser_P = Partial<IUser>;
export type IUser_S = { [Property in keyof IUser_P]: 1 | -1 };

export interface IUserCommon {
    accessToken?: string;
    refreshToken?: string;

    // Set on the login / mfa-verify response when the credentials were accepted but a second
    // factor is still owed. When present there is deliberately no accessToken alongside it.
    mfaChallenge?: IMfaChallengeResponse;

    // Populated exactly once, on the response that mints a fresh batch of recovery codes
    // (first MFA success or authenticator enrolment). The UI must make the user save them.
    recoveryCodes?: string[];
}

export interface IUserSettings {
    sandbox: IUserSettingsSandbox;
    dockerFile: string;
    dockerFileBase: string; // override of Dockerfile.base (base sandbox image). Empty means use default Dockerfile.base.
    dockerFileExtendedBase: string; // override of Dockerfile.extended-base (extended base sandbox image). Empty means use default Dockerfile.extended-base.
    pnpmWorkspaceYaml: string; // override of pnpm-workspace.yaml used by the sandbox pnpm install. Empty means use default pnpm-workspace.yaml.
    hashOfDockerfile: string;
    hashOfDockerfileBase: string;
    hashOfDockerfileExtendedBase: string;
    hashOfPnpmWorkspaceYaml: string;
    hashOfRunCommand: string;
    allowedOrigins: string[];

    // calculated properties // $$$$_user_calculated_properties
    allowedOriginsMap: Map<string, boolean>;
}

export interface IUserSettingsSandbox {
    /** The sandboxes of a language on every server : 0 automatic, from the cores of each server. */
    sandboxCount?: number;
    /** Minutes an idle sandbox stays : null the default of each server, 0 never. */
    removeSandboxInactiveSinceMinutes?: number | null;
    /** What some servers do otherwise. */
    servers?: ISandboxServerSettings[];
    automaticSandboxRestartInSeconds: number;
    /** Where the code of each family of languages runs : its runtime, version, packages and Dockerfile. */
    environments?: ISandboxEnvironments;
    /** What a sandbox of every runtime may take of its server. */
    resources?: ISandboxResources;
    /** What the Edge Functions of the Supabase project of the account run in. */
    edgeFunctions?: ISandboxFunctions;
    /** Before the environments : the packages of npm of the account. Read for the environment of JavaScript until it is saved. */
    dependencies: ILibraryDependencies;
    dependenciesUI: ILibraryDependencies; // it is calculated property only for UI
}

export interface ILibraryDependencies {
    nodeJS: ISandboxDependency[]; // it will be key value pairs for upgraded or additional packages for that user sandbox.
}

export interface ISandboxDependency {
    name: string;
    version: string;
    active: boolean;

    // dynamic fields
    isReadOnly?: boolean;
    isDefault?: boolean; // default package.json dependency

    // calculated property
    rowId?: string; // counter for UI

    // non db properties;
    id?: number;
}
