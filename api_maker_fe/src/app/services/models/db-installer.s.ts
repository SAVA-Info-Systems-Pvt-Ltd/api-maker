import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import {
    IDbCatalog, IDbDetails, IDbEngine, IDbInstalled, IDbInstallRequest, IDbJob, IDbList, IDbSuggestion,
} from '../../interfaces/shared/models/IDbInstaller';
import { IUser } from '../../interfaces/shared/models/IUser';

/** The logos of the engines : the ones of the instances of the same type. */
const LOGOS: { [engine: string]: string } = {
    mongodb: './assets/images/svg/MONGO_DB.svg',
    postgresql: './assets/images/svg/POSTGRE_SQL_DB.svg',
    mysql: './assets/images/svg/MYSQL_DB.svg',
    mariadb: './assets/images/svg/MARIA_DB.svg',
};

/** The engine the installer installs for a type of instance (EInstanceType), none for the others. */
const ENGINE_OF_TYPE: { [instanceType: string]: string } = {
    MONGO_DB: 'mongodb',
    POSTGRE_SQL_DB: 'postgresql',
    MYSQL_DB: 'mysql',
    MARIA_DB: 'mariadb',
};

export function engineLogo(engine: string): string {
    return LOGOS[engine] || './assets/images/svg/MONGO_DB.svg';
}

export function engineOfInstanceType(instanceType: string): string | undefined {
    return ENGINE_OF_TYPE[instanceType];
}

/** The name of an engine, from the catalog, else its id. */
export function engineName(engines: IDbEngine[], engine: string): string {
    return (engines || []).find(e => e.id === engine)?.name || engine;
}

/** Whether a database runs : what Docker says. */
export function isRunning(db: Pick<IDbInstalled, 'state'>): boolean {
    return db?.state === 'running';
}

/** The tone of a state of Docker, for a g-dot : on, off, warn, danger. */
export function stateTone(state: string): 'on' | 'off' | 'warn' | 'danger' {
    switch (state) {
        case 'running': return 'on';
        case 'restarting': case 'paused': case 'created': return 'warn';
        case 'dead': return 'danger';
        default: return 'off';
    }
}

/** Whether an install still runs. */
export function isJobRunning(job: IDbJob): boolean {
    return !!job && job.state === 'running';
}

/**
 * The Database Installer (`/api/sites/database-installer/:apiPath/…`). The root user asks under `root`, an admin under
 * its own path. Passwords travel inside the encrypted channel of the panel.
 */
@Injectable({ providedIn: 'root' })
export class DbInstallerS {
    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    private page(name: string) {
        return environment.BE_HOST_PORT_SITES + `/database-installer/${this.authCS.getUserPath() || 'root'}/${name}`;
    }

    private ask<T>(name: string, body: any = {}): Promise<IAPIResponse<T>> {
        return this.http.post<IAPIResponse<T>>(this.page(name), body).toPromise();
    }

    /** The engines, their versions, the servers and how each one is laid out. */
    catalog() {
        return this.ask<IDbCatalog>('catalog');
    }

    /** Everything an install of `engine` on `server` needs : a free name, a free port, a password… */
    suggest(engine: string, server: string) {
        return this.ask<IDbSuggestion>('suggest', { engine, server });
    }

    /** An install started on its server : it runs in the background, `job` says where it stands. */
    install(request: IDbInstallRequest) {
        return this.ask<{ job: IDbJob }>('install', request);
    }

    job(id: string) {
        return this.ask<{ job: IDbJob }>('job', { id });
    }

    /** The databases of every server, the installs of the last day, the instances made of the databases. */
    list() {
        return this.ask<IDbList>('list');
    }

    action(db: IDbInstalled, action: 'start' | 'stop' | 'restart') {
        return this.ask<{ done: boolean; pending?: boolean }>('action', { server: db.server, container: db.container, action });
    }

    logs(db: IDbInstalled, lines = 400) {
        return this.ask<{ text: string }>('logs', { server: db.server, container: db.container, lines });
    }

    /** Its password and every way to connect to it. */
    details(db: IDbInstalled) {
        return this.ask<IDbDetails>('details', { server: db.server, container: db.container });
    }

    /** Its instance made : the instance it has already when it has one, never two. */
    attach(db: IDbInstalled) {
        return this.ask<{ instance: { name: string; apiPath: string; secretPath: string } }>('attach', { server: db.server, container: db.container });
    }

    remove(db: IDbInstalled, deleteData: boolean, removeInstance: boolean) {
        return this.ask<{ done: boolean; pending?: boolean; instanceRemoved?: boolean }>('remove', {
            server: db.server, container: db.container, deleteData, removeInstance,
        });
    }
}
