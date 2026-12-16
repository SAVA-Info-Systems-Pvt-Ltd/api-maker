import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { IAPIResponse } from '../../../assets/schema-types/types';
import {
    ESandboxFamily,
    INativeOverview,
    INativeRelease,
    ISandboxCatalog,
    ISandboxDockerfilePreview,
    ISandboxEnvironment,
    ISandboxFoundPackage,
    ISandboxOverview,
} from '../../interfaces/shared/models/ISandbox';

/** The settings of the sandboxes : runtimes, environments, images and the packages of every registry. */
@Injectable({ providedIn: 'root' })
export class SandboxS {
    private readonly base = () => environment.BE_HOST_PORT_SITES + '/sandbox';

    constructor(private http: HttpClient) {
    }

    /** The families of languages and their runtimes, with the registries of their packages. */
    catalog() {
        return this.http.get<IAPIResponse<ISandboxCatalog>>(`${this.base()}/catalog`).toPromise();
    }

    /** The environments of the account : the state of their images on every server, their sandboxes here. */
    overview() {
        return this.http.get<IAPIResponse<ISandboxOverview>>(`${this.base()}/overview`).toPromise();
    }

    /** The versions of a runtime its official image has, newest first. */
    runtimeVersions(runtime: string) {
        return this.http.get<IAPIResponse<{ runtime: string; versions: string[] }>>(`${this.base()}/runtime-versions`, { params: { runtime } }).toPromise();
    }

    /** The Dockerfile an environment being edited would be built from. */
    dockerfilePreview(family: ESandboxFamily, environment: ISandboxEnvironment) {
        return this.http.post<IAPIResponse<ISandboxDockerfilePreview>>(`${this.base()}/dockerfile-preview`, {
            family,
            ...environment,
        }).toPromise();
    }

    /** The sandboxes of a family made anew on every server, and its image built. */
    /** Makes the sandboxes of a runtime of a family anew (the runtime the family runs on by default when none is named). */
    rebuild(family: ESandboxFamily, runtime?: string) {
        return this.http.post<IAPIResponse<{ family: string; image: string }>>(`${this.base()}/rebuild`, runtime ? { family, runtime } : { family }).toPromise();
    }

    /** The packages a text finds in a registry. */
    searchPackages(registry: string, q: string) {
        return this.http.get<IAPIResponse<{ registry: string; packages: ISandboxFoundPackage[] }>>(`${this.base()}/packages/search`, {
            params: {
                registry,
                q,
            },
        }).toPromise();
    }

    /** The languages of the native code : what the account installed, and where every server stands. */
    nativeLanguages(adminId?: string) {
        return this.http.get<IAPIResponse<INativeOverview>>(`${this.base()}/native-languages`, adminId ? { params: { adminId } } : {}).toPromise();
    }

    /** The releases of a language its publisher offers for the platform of the server, newest first. */
    nativeReleases(language: string, refresh = false) {
        return this.http
            .get<IAPIResponse<{ language: string; platform: string; releases: INativeRelease[] }>>(`${this.base()}/native-languages/releases`, {
                params: refresh ? { language, refresh: 'true' } : { language },
            })
            .toPromise();
    }

    /** An install which failed is tried again on every server. */
    retryNativeLanguage(language: string, version: string) {
        return this.http.post<IAPIResponse<{ language: string; version: string }>>(`${this.base()}/native-languages/retry`, { language, version }).toPromise();
    }

    /** The versions of a package of a registry, newest first. */
    packageVersions(registry: string, name: string) {
        return this.http.get<IAPIResponse<{ registry: string; name: string; versions: string[] }>>(`${this.base()}/packages/versions`, {
            params: {
                registry,
                name,
            },
        }).toPromise();
    }
}
