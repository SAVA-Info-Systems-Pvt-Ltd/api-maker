/**
 * The settings of the sandboxes : where the code of an account runs. The settings of each family of languages
 * (`settings.sandbox.environments.<family>`) : the runtime its code runs on when it names none, with its version and
 * Dockerfile, the packages of the family, and the same two for each other runtime of the family the account uses
 * (`runtimes`). Every piece of code can name its runtime (`codeRuntime`).
 */

/** The families of languages : the code of the languages of a family runs on the same runtimes. */
export type ESandboxFamily = 'javascript';

/** A runtime as the backend offers it (`GET /api/sites/sandbox/catalog`). */
export interface ISandboxRuntimeInfo {
    /** `node`, `bun`, `python`… : what an environment stores. */
    name: string;
    /** What a person calls it : `Node.js`. */
    label: string;
    /** The version when the environment names none. */
    defaultVersion: string;
    /** The oldest version API Maker runs the runtime in : an older one is neither offered nor saved. */
    oldestVersion: string;
    /** The versions offered when Docker Hub can not be asked, newest first. */
    versions: string[];
    /** Where its packages come from (`npm`, `pypi`, `packagist`, `nuget`, `go`, `crates`, `maven`). */
    registry: string;
    /** The image of a version : `{version}` stands for the version. */
    image: string;
    dockerHub: { repository: string; tag: string };
    /** The Dockerfile a new environment starts as, with the markers the backend fills in. */
    dockerfile: string;
}

export interface ISandboxFamilyInfo {
    family: ESandboxFamily;
    label: string;
    /** What code of the family is saved as (`codeLanguage`). */
    language: string;
    /** The language of the code editors. */
    editor: string;
    /** What a new piece of code of the family starts as. `null` for TypeScript : each kind of code has its own. */
    template: string | null;
    defaultRuntime: string;
    runtimes: ISandboxRuntimeInfo[];
}

export interface ISandboxRegistryInfo {
    name: string;
    label: string;
    /** Whether the registry can be searched; else a package is looked up by its exact name. */
    searches: boolean;
}

export interface ISandboxCatalog {
    families: ISandboxFamilyInfo[];
    registries: ISandboxRegistryInfo[];
}

/** A package an environment installs. */
export interface ISandboxPackage {
    name: string;
    /** Empty for the latest one. */
    version: string;
    /** A package switched off stays in the list without being installed. */
    active: boolean;
}

/** What is set for one runtime : its version and its Dockerfile. */
export interface ISandboxRuntimeSettings {
    /** Empty for the default version of the runtime. */
    version: string;
    /** Empty for the default Dockerfile of the runtime. */
    dockerfile: string;
}

/** The environment of a family, as it is stored. */
export interface ISandboxEnvironment extends ISandboxRuntimeSettings {
    /** The runtime code of the family runs on when it names none : `version` and `dockerfile` are its own. */
    runtime: string;
    /** The packages of the family : every runtime of it has them. */
    packages: ISandboxPackage[];
    /** The other runtimes of the family : what is set for each, by its name. */
    runtimes?: { [runtime: string]: ISandboxRuntimeSettings };
}

export type ISandboxEnvironments = { [family in ESandboxFamily]?: ISandboxEnvironment };

/** The state of the image of an environment on one server. */
export interface ISandboxBuild {
    state: 'building' | 'ready' | 'failed';
    image: string;
    runtime: string;
    startedAt?: number;
    finishedAt?: number;
    /** The end of what the build printed. */
    log?: string;
    error?: string;
    /** The image was there already : nothing was built. */
    present?: boolean;
}

/** A sandbox which runs on the server the panel asked. */
export interface ISandboxRunning {
    name: string;
    port: number;
    runners: number;
    running: number;
    ageSeconds: number;
    idleSeconds: number;
    image: string;
}

export interface ISandboxOverviewEnvironment {
    family: ESandboxFamily;
    runtime: string;
    /** Whether code of the family which names no runtime runs here. */
    isDefault?: boolean;
    /**
     * Whether code of the account runs here : its image is made ready before a run needs it. Without code of it, the image
     * is downloaded and built when code of the language is saved, or first runs. Not said by a server of before.
     */
    needed?: boolean;
    version: string;
    baseImage: string;
    packages: number;
    /** By the id of the server. */
    builds: { [serverId: string]: ISandboxBuild };
    /** Its sandboxes on the server which answered. */
    sandboxes: ISandboxRunning[];
    /** Its sandboxes on every server which said them, by the id of the server : a server which did not answer is not there. */
    sandboxesOn?: { [serverId: string]: ISandboxRunning[] };
}

/**
 * A server of the installation as the page of the sandboxes shows it : the ones which are there, the ones images were
 * built on, and the ones the account keeps settings for.
 */
export interface ISandboxServerInfo {
    name: string;
    address: string;
    /** The version of API Maker it runs. */
    version?: string;
    /** Whether it said in the last seconds that it is there. */
    live?: boolean;
    /** Its CPU cores : the most runners each of its sandboxes opens. Unknown for a server which is not there. */
    cores?: number | null;
    /** The sandboxes of a language it runs when the count is automatic : one, whose runners grow to its cores. */
    automaticCount?: number | null;
    /** How long an idle sandbox stays there when the account says nothing, in minutes : 0 never. */
    defaultIdleMinutes?: number | null;
}

export interface ISandboxOverview {
    /** The id of the server which answered. */
    server: string;
    /** What the panel calls each server, by its id. */
    servers: { [serverId: string]: ISandboxServerInfo };
    /** The sandboxes of a language the account has at most on the server which answered. */
    sandboxCount: number;
    /** What the automatic count is on the server which answered (one sandbox), and its cores (the runners of each). */
    automaticCount?: number;
    cores?: number;
    /** How long an idle sandbox of the account stays on the server which answered, in minutes : 0 never. */
    idleMinutes?: number;
    /** How long it stays there when the account says nothing (Deployment settings), in minutes : 0 never. */
    defaultIdleMinutes?: number;
    environments: ISandboxOverviewEnvironment[];
}

/** What an account keeps for one server (`settings.sandbox.servers`) : the ones of every server, otherwise. */
export interface ISandboxServerSettings {
    /** The id of the server : its uniqueServerId, else its machine and port. */
    server: string;
    /** What the server was called when this was saved : shown while it is not there. */
    name: string;
    /** The sandboxes of a language on that server : 0 automatic, null the count of every server. */
    sandboxCount: number | null;
    /** Minutes an idle sandbox stays on that server : 0 never, null the minutes of every server. */
    removeSandboxInactiveSinceMinutes: number | null;
}

/** How many sandboxes an account runs on the servers, and how long an idle one stays : what the page edits. */
export interface ISandboxCapacity {
    /** The sandboxes of a language on every server : 0 automatic (from the cores of each server). */
    sandboxCount: number;
    /** Minutes an idle sandbox stays on every server : null the default of each server, 0 never. */
    idleMinutes: number | null;
    /** What some servers do otherwise. */
    servers: ISandboxServerSettings[];
}

/** The Dockerfile an environment would be built from. */
export interface ISandboxDockerfilePreview {
    dockerfile: string;
    baseImage: string;
    runtime: string;
    version: string;
    /** Why the environment can not be built, when it can not. */
    error?: string;
}

/** A package a search of a registry found. */
export interface ISandboxFoundPackage {
    name: string;
    version: string;
    description: string;
}

/**
 * The languages of the native code (`runOnNativeProcess`) : the versions an account installs on the servers themselves
 * (`__native_languages_installed`), and the one its native code of each language runs on
 * (`settings.nativeLanguages.<language>`). The sandboxes do not use them : their images have their runtime.
 */

/** What an account chose for one language : the versions installed for it, and the one its native code runs on. */
export interface INativeChosen {
    versions: string[];
    /** Empty : the program of the server's own PATH. */
    use: string;
}

/** A language of the native code (`GET /api/sites/sandbox/native-languages`). */
export interface INativeLanguage {
    /** The runtime it is : `node`, `bun`, `python`… */
    id: string;
    name: string;
    family: ESandboxFamily;
    /** `runtime`, `toolchain`, `SDK`, `JDK`, `compiler`. */
    what: string;
    /** The program its runner is started with. */
    program: string;
    oldest: string;
    recommended: string;
    from: string;
    homepage: string;
    packages: string;
    /** Why it runs no native code on the platform of the server which answered. */
    unsupported?: string | null;
    /** What to know on that platform. */
    notes?: string[];
}

/** Where an install stands. */
export interface INativeProgress {
    stage: 'download' | 'unpack' | 'check';
    done: number;
    /** 0 when not known. */
    total: number;
}

/** A build installed on a server. */
export interface INativeInstalled {
    id: string;
    version: string;
    platform: string;
    from: string;
    urls: string[];
    checked: boolean;
    baseline: boolean;
    bytes: number;
    installedAt: number;
    /** What its program said of its version. */
    said: string;
}

/** An install going on on a server, or one which failed. */
export interface INativeJob {
    id: string;
    version: string;
    state: 'installing' | 'failed';
    progress?: INativeProgress;
    error: string;
    at: number;
}

/** A program of a language the PATH of a server finds. */
export interface INativeFound {
    id: string;
    said: string;
    program: string;
}

/** What a server says of the languages on it. */
export interface INativeBoard {
    server: string;
    name: string;
    platform: string;
    folder: string;
    freeMb: number;
    installed: INativeInstalled[];
    jobs: INativeJob[];
    system: INativeFound[];
    updatedAt: number;
}

export interface INativeOverview {
    /** The server which answered. */
    server: string;
    platform: string;
    folder: string;
    languages: INativeLanguage[];
    chosen: { [language: string]: INativeChosen };
    servers: { [serverId: string]: INativeBoard };
    mostVersions: number;
}

/** A file of a release. */
export interface INativeAsset {
    name: string;
    url: string;
    format: 'tarGz' | 'zip' | 'file';
    sha256?: string;
    sha512?: string;
    size?: number;
}

/** A version of a language its publisher offers for the platform of the server which answered. */
export interface INativeRelease {
    id: string;
    version: string;
    line: string;
    date: string;
    tags: string[];
    assets: INativeAsset[];
    from: string;
    note: string;
    ffi?: boolean;
    recommended: boolean;
    downloadBytes: number;
    diskBytes: number;
    estimated: boolean;
    /** What its files are checked with when it is installed : `SHA-256`, `SHA-512`, empty for none. */
    checksum: string;
}
