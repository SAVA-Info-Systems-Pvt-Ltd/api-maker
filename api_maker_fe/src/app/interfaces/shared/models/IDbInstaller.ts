/**
 * The Database Installer (`/api/sites/database-installer/:apiPath/…`) : MongoDB, PostgreSQL, MySQL and MariaDB installed
 * in Docker containers on a server of the installation, managed from the panel, an instance made of them in one click.
 */

/** The engines the installer installs, as the backend and Launchpad name them. */
export type TDbEngine = 'mongodb' | 'postgresql' | 'mysql' | 'mariadb';

/** A version : a tag of the official image of its engine. */
export interface IDbVersion {
    key: string; // "17"
    label: string; // "PostgreSQL 17"
    image: string; // "postgres:17"
    recommended: boolean;
}

export interface IDbEngine {
    id: TDbEngine;
    name: string;
    instanceType: string; // EInstanceType : "POSTGRE_SQL_DB"
    tagline: string;
    defaultPort: number;
    containerPort: number;
    defaultUser: string;
    suggestedName: string;
    versions: IDbVersion[];
    readySeconds: number;
    docs: string;
}

/** A server of the installation, as it said how its machine is laid out. */
export interface IDbServer {
    id: string;
    name: string;
    address: string;
    here: boolean;
    answered: boolean;
    /** cloud : a server of Launchpad's Cloud mode ; local-run : a folder of Launchpad's Local mode ; standalone. */
    layout: 'cloud' | 'local-run' | 'standalone' | null;
    docker: boolean;
    error: string;
    platform: string;
}

export interface IDbCatalog {
    engines: IDbEngine[];
    servers: IDbServer[];
    root: boolean;
    canAttach: boolean;
    defaultDatabase: string;
}

/** What an install needs, worked out by the server : every field can be changed before it starts. */
export interface IDbSuggestion {
    engine: TDbEngine;
    version: string;
    name: string;
    port: number;
    username: string;
    password: string;
    database: string;
    /** local : this machine and its containers reach it ; network : the other servers too. */
    reach: 'local' | 'network';
    attach: boolean;
    /** With `attach` : the first database gets the default data (a small shop, and the sample APIs which use it). */
    defaultData?: boolean;
    /** MongoDB : runs as a replica set of one member (transactions, change streams). Off : it runs alone (the default). */
    replicaSet?: boolean;
}

export interface IDbInstallRequest extends IDbSuggestion {
    server: string;
}

/** A database installed on a server. Its password is never in it : see `details`. */
export interface IDbInstalled {
    id: string;
    name: string;
    engine: TDbEngine | string;
    version: string;
    image: string;
    container: string;
    port: number;
    username: string;
    database: string;
    account: string;
    layout: string;
    storage: string;
    reach: string;
    host: string;
    createdAt: number;
    by: string;
    /** MongoDB : it runs as a replica set of one member. */
    replicaSet?: boolean;
    /** What Docker says : running, exited, created, restarting, paused, dead. */
    state: string;
    status: string;
    server: string;
    serverName: string;
    /** installer, or launchpad for a database Launchpad runs (managed from Launchpad). */
    managedBy: string;
    /** The instance made of it. */
    instance?: string | null;
}

export interface IDbJobStep {
    key: 'pull' | 'create' | 'start' | 'database' | 'instance' | string;
    label: string;
    state: 'pending' | 'running' | 'done' | 'failed' | 'skipped';
    detail: string;
}

/** An install, as its server writes it while it runs. */
export interface IDbJob {
    id: string;
    account: string;
    by: string;
    server: string;
    serverName: string;
    name: string;
    engine: TDbEngine | string;
    version: string;
    port: number;
    container: string;
    attach: boolean;
    state: 'running' | 'done' | 'failed';
    steps: IDbJobStep[];
    progress: number;
    message: string;
    error: string;
    log: string[];
    startedAt: number;
    endedAt: number;
    instance: string;
}

export interface IDbList {
    databases: IDbInstalled[];
    /** The databases Launchpad runs on the servers (the root user only). */
    launchpad: IDbInstalled[];
    jobs: IDbJob[];
    servers: { id: string; name: string; answered: boolean; error: string }[];
}

export interface IDbConnection {
    kind: 'apimaker' | 'uri' | 'jdbc' | 'cli' | 'docker' | string;
    label: string;
    value: string;
    secret: boolean;
}

export interface IDbDetails {
    database: IDbInstalled;
    password: string;
    connections: IDbConnection[];
    secretPath: string;
}
