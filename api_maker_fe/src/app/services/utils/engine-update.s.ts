import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { IAPIResponse } from 'src/assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { ENavigationMenu } from '../../enums/shared/ENavigationMenu';

/** What the server says of its version (`GET /instances/settings/engine-version`). */
export interface IEngineVersion {
    /** The version this server runs. */
    current: string;
    /** The latest version on npm. Missing when the server could not reach npm. */
    latest?: string;
    /** The latest version is newer than the one this server runs. */
    newer: boolean;
}

/** A newer version of the engine is out. */
export interface IEngineUpdate {
    current: string;
    latest: string;
}

/** How often an open panel asks again. The server asks npm at most every 6 hours, whoever asks it. */
const ASK_EVERY_MS = 3 * 60 * 60 * 1000;

/** The page which installs another version. */
export const ENGINE_UPDATE_ROUTE: string = ENavigationMenu.DeployAPIMaker;

/** The update the answer of the server tells of : `null` when there is none, or when nobody knows. */
export function updateOf(answer: IEngineVersion | null | undefined): IEngineUpdate | null {
    if (!answer?.newer || !answer.latest || !answer.current) return null;
    return {
        current: answer.current,
        latest: answer.latest,
    };
}

/** The words under the pointer. */
export function updateTipOf(update: IEngineUpdate): string {
    return `Version ${update.latest} is available. This server runs ${update.current}. Upgrade when it suits you.`;
}

/**
 * The quiet mark of a new version of the engine : a small chip in the top bar, and a dot on Upgrade Engine on the
 * dashboard. The top bar starts it for the people who can open that page (administrators and developers).
 */
@Injectable({ providedIn: 'root' })
export class EngineUpdateS {
    /** The newer version, or `null`. */
    update: IEngineUpdate | null = null;
    private timer?: ReturnType<typeof setInterval>;

    constructor(private http: HttpClient) {}

    /** Asks now, then every few hours. Once a page load. */
    start(): void {
        if (this.timer) return;
        this.check().then();
        this.timer = setInterval(() => this.check().then(), ASK_EVERY_MS);
    }

    stop(): void {
        clearInterval(this.timer);
        this.timer = undefined;
    }

    get tip(): string {
        return this.update ? updateTipOf(this.update) : '';
    }

    /** Whether a page of the dashboard is Upgrade Engine, and a newer version is out. */
    marks(route?: string): boolean {
        return !!this.update && route === ENGINE_UPDATE_ROUTE;
    }

    async check(): Promise<void> {
        try {
            const resp = await this.http.get<IAPIResponse<IEngineVersion>>(`${environment.BE_HOST_PORT_SITES}/instances/settings/engine-version`).toPromise();
            this.update = resp?.success ? updateOf(resp.data) : null;
        } catch (e) {
            // No mark : an older server has no such page. It is never worth a message.
            this.update = null;
        }
    }
}
