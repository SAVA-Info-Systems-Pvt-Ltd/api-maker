import { Component, EventEmitter, Input, Output } from '@angular/core';
import {
    ISandboxCapacity,
    ISandboxOverview,
    ISandboxResources,
    ISandboxServerInfo,
    ISandboxServerSettings,
} from '../../../../interfaces/shared/models/ISandbox';
import { usualRunners } from '../sandbox-resources';

/** The most sandboxes of a language on a server. */
export const MOST_SANDBOXES = 50;
/** The most minutes an idle sandbox stays before it goes : a year. 0 keeps it. */
export const MOST_IDLE_MINUTES = 525600;
/**
 * The sandboxes of a language a server runs when the count is automatic (0) : one, whose runners grow to as many as the
 * server has CPU cores while all of them are busy, as the server counts them (`AUTOMATIC_COUNT`).
 */
export const AUTOMATIC_COUNT = 1;
/**
 * How long an idle sandbox stays when neither the account nor the server says it (`removeSandboxInactiveSinceMinutes`
 * of the installation) : never.
 */
const DEFAULT_IDLE_MINUTES = 0;

/** A number of minutes as a person reads it : `never` for 0, half a minute at the least. */
export function idleText(minutes: number): string {
    if (minutes === 0) return 'never';
    if (minutes == null || !isFinite(minutes) || minutes < 0) return '';
    const seconds = Math.round(Math.max(0.5, minutes) * 60);
    if (seconds < 60) return `${seconds} s`;
    if (seconds < 3600) {
        const whole = seconds / 60;
        return `${Number.isInteger(whole) ? whole : whole.toFixed(1)} min`;
    }
    if (seconds < 86400) {
        const hours = Math.floor(seconds / 3600);
        const rest = Math.round((seconds % 3600) / 60);
        return rest ? `${hours} h ${rest} min` : `${hours} h`;
    }
    const days = Math.floor(seconds / 86400);
    const hours = Math.round((seconds % 86400) / 3600);
    return hours ? `${days} d ${hours} h` : `${days} d`;
}

/** A count typed or stepped : a whole number from 0 (automatic) to 50. Nothing, or what is no number, is 0. */
export function countOf(value: any): number {
    const count = typeof value === 'string' ? Number(value.trim() || NaN) : Number(value);
    if (value == null || value === '' || !isFinite(count)) return 0;
    return Math.min(MOST_SANDBOXES, Math.max(0, Math.round(count)));
}

/** Minutes typed : null for nothing (the default), else a number from 0 (never) to a year. */
export function minutesOf(value: any): number | null {
    if (value == null || value === '') return null;
    const minutes = Number(value);
    if (!isFinite(minutes)) return null;
    return Math.min(MOST_IDLE_MINUTES, Math.max(0, minutes));
}

/** A server as the card shows it : what it is, what the account keeps for it, and what it runs with. */
export interface ICapacityRow {
    id: string;
    name: string;
    isThis: boolean;
    /** It said in the last seconds that it is there. */
    live: boolean;
    /** Its CPU cores : the most runners each of its sandboxes opens. Not known while it is away. */
    cores: number | null;
    version: string;
    /** The sandboxes of a language it runs when the count is automatic : one. */
    automatic: number;
    /** What the account keeps for it, when it has settings of its own. */
    own: ISandboxServerSettings | null;
    /** The sandboxes of a language it runs. */
    count: number;
    /** The count is automatic : one sandbox, its runners up to the cores. */
    isAutomatic: boolean;
    /** Minutes an idle sandbox stays there : 0 never. */
    idle: number;
    /** Where those minutes come from : its own settings, the ones of every server, the default of the server. */
    idleFrom: 'server' | 'every' | 'default';
}

/**
 * How many sandboxes of each language the account runs on the servers, how long an idle one stays, and when they
 * start anew : for every server, and for some servers of their own (`settings.sandbox` : `sandboxCount`,
 * `removeSandboxInactiveSinceMinutes`, `servers`, `automaticSandboxRestartInSeconds`). The card of the sandboxes of the
 * Sandbox Settings page : the page saves what it edits.
 */
@Component({
    selector: 'app-sandbox-capacity-c',
    templateUrl: './sandbox-capacity.c.html',
    styleUrls: ['./sandbox-capacity.c.scss'],
})
export class SandboxCapacityC {
    readonly MOST_SANDBOXES = MOST_SANDBOXES;
    readonly idleText = idleText;

    /** What the page edits : changed in place. */
    @Input() capacity: ISandboxCapacity = {
        sandboxCount: 0,
        idleMinutes: null,
        servers: [],
    };

    /** The servers and the server which answered. Null while it is asked. */
    @Input() overview: ISandboxOverview = null;
    /** What a sandbox may take (the tab Resources) : fewer runners fit in one with less. */
    @Input() resources: ISandboxResources = {};
    /** Seconds after which a sandbox starts anew : null never. */
    @Input() restart: number = null;
    @Output() restartChange = new EventEmitter<number>();

    /** The rows as they were made last, and what they were made of : made again only when that changed. */
    private made: { key: string; rows: ICapacityRow[] } = {
        key: '',
        rows: [],
    };

    // ───────────────────────────────── every server ─────────────────────────────────

    /** One more or one less sandbox on every server : below 1 is automatic. */
    stepEvery(delta: number) {
        this.capacity.sandboxCount = countOf((this.capacity.sandboxCount || 0) + delta);
    }

    setEvery(value: any) {
        this.capacity.sandboxCount = countOf(value);
    }

    setEveryIdle(value: any) {
        // A field emptied is the default of each server ; 0 typed is never.
        this.capacity.idleMinutes = minutesOf(value);
    }

    /** Never removed, or back to the default of each server. */
    toggleEveryNever() {
        this.capacity.idleMinutes = this.capacity.idleMinutes === 0 ? null : 0;
    }

    /**
     * Whether idle sandboxes stay on every server, as this server runs it : said so (0), or nothing said and the default
     * of the server is never (the default of API Maker). Never is the choice shown then.
     */
    get everyNever(): boolean {
        return this.capacity.idleMinutes === 0 || (this.capacity.idleMinutes == null && this.defaultIdle === 0);
    }

    /** Whether idle sandboxes stay on a server with settings of its own : said so, or as every server. */
    serverNever(row: ICapacityRow, own: ISandboxServerSettings): boolean {
        if (own.removeSandboxInactiveSinceMinutes != null) return own.removeSandboxInactiveSinceMinutes === 0;
        return (this.capacity.idleMinutes ?? (this.overview?.servers?.[row.id]?.defaultIdleMinutes ?? this.defaultIdle)) === 0;
    }

    setRestart(value: any) {
        const seconds = value === '' || value == null ? null : Number(value);
        this.restartChange.emit(seconds == null || !isFinite(seconds) || seconds <= 0 ? null : seconds);
    }

    /** The server which answered, as a row. */
    get here(): ICapacityRow {
        return this.rows.find(row => row.isThis) || null;
    }

    /** How long an idle sandbox stays on the server which answered when the account says nothing. */
    get defaultIdle(): number {
        const fromHere = this.overview?.servers?.[this.overview?.server]?.defaultIdleMinutes;
        return fromHere ?? this.overview?.defaultIdleMinutes ?? DEFAULT_IDLE_MINUTES;
    }

    // ───────────────────────────────── each server ─────────────────────────────────

    /**
     * Every server : the ones which are there (the one which answered first), then the ones the account keeps
     * settings for which are not there now. Each with the count and the idle minutes it runs with. A server the
     * overview knows only from the images it built once, which is not there now, is no row.
     */
    get rows(): ICapacityRow[] {
        const key = JSON.stringify([this.overview?.server, this.overview?.servers, this.overview?.automaticCount, this.overview?.cores, this.capacity]);
        if (key === this.made.key) return this.made.rows;
        const kept = new Set((this.capacity?.servers || []).map(o => o.server));
        const servers: { [id: string]: ISandboxServerInfo } = {};
        for (const [id, info] of Object.entries(this.overview?.servers || {})) {
            if (id === this.overview?.server || info.live !== false || kept.has(id)) servers[id] = info;
        }
        for (const own of this.capacity?.servers || []) {
            if (own.server && !servers[own.server]) {
                servers[own.server] = {
                    name: own.name || own.server,
                    address: '',
                    live: false,
                };
            }
        }
        const rows = Object.keys(servers).map(id => this.rowOf(id, servers[id]));
        rows.sort((a, b) => Number(b.isThis) - Number(a.isThis) || Number(b.live) - Number(a.live) || a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
        this.made = {
            key,
            rows,
        };
        return rows;
    }

    private rowOf(id: string, info: ISandboxServerInfo): ICapacityRow {
        const isThis = id === this.overview?.server;
        const own = (this.capacity?.servers || []).find(o => o.server === id) || null;
        const cores = info.cores ?? (isThis ? this.overview?.cores : null) ?? null;
        const automatic = info.automaticCount ?? (isThis ? this.overview?.automaticCount : null) ?? AUTOMATIC_COUNT;
        const said = own && own.sandboxCount != null ? own.sandboxCount : this.capacity?.sandboxCount || 0;
        let idle: number;
        let idleFrom: ICapacityRow['idleFrom'];
        if (own && own.removeSandboxInactiveSinceMinutes != null) {
            idle = own.removeSandboxInactiveSinceMinutes;
            idleFrom = 'server';
        } else if (this.capacity?.idleMinutes != null) {
            idle = this.capacity.idleMinutes;
            idleFrom = 'every';
        } else {
            idle = info.defaultIdleMinutes ?? this.overview?.defaultIdleMinutes ?? DEFAULT_IDLE_MINUTES;
            idleFrom = 'default';
        }
        return {
            id,
            name: info.name || own?.name || id,
            isThis,
            live: isThis || !!info.live,
            cores: cores || null,
            version: info.version || '',
            automatic,
            own,
            count: said > 0 ? said : automatic,
            isAutomatic: !(said > 0),
            idle,
            idleFrom,
        };
    }

    trackById(index: number, row: ICapacityRow) {
        return row.id;
    }

    /**
     * A server has settings of its own, or the ones of every server again : a server which is not running now is then
     * forgotten. Its own start as what it runs with : the count of every server, and the idle minutes of every server
     * until some are typed.
     */
    setOwn(row: ICapacityRow, on: boolean) {
        const servers = this.capacity.servers = this.capacity.servers || [];
        if (!on) {
            this.capacity.servers = servers.filter(o => o.server !== row.id);
            return;
        }
        if (servers.some(o => o.server === row.id)) return;
        servers.push({
            server: row.id,
            name: row.name,
            sandboxCount: this.capacity.sandboxCount || 0,
            removeSandboxInactiveSinceMinutes: null,
        });
    }

    stepServer(own: ISandboxServerSettings, delta: number) {
        own.sandboxCount = countOf((own.sandboxCount || 0) + delta);
    }

    setServerCount(own: ISandboxServerSettings, value: any) {
        own.sandboxCount = countOf(value);
    }

    setServerIdle(own: ISandboxServerSettings, value: any) {
        own.removeSandboxInactiveSinceMinutes = minutesOf(value);
    }

    toggleServerNever(own: ISandboxServerSettings) {
        own.removeSandboxInactiveSinceMinutes = own.removeSandboxInactiveSinceMinutes === 0 ? null : 0;
    }

    /** The most runners each sandbox opens on a server with these cores : as many, or what the tab Resources says. */
    runnersOn(cores: number): number {
        return usualRunners(this.resources, cores);
    }

    /** What the runners of a sandbox grow to on a server with these cores, in words. */
    runnersFrom(cores: number): string {
        return this.runnersOn(cores) === cores ? 'its cores' : 'the limits of the tab Resources';
    }

    /** What a row says of its count, in words. */
    countTitle(row: ICapacityRow): string {
        const each = `${row.count} sandbox${row.count === 1 ? '' : 'es'} at most`;
        const most = row.cores ? this.runnersOn(row.cores) : 0;
        const grow = most === row.cores ? `to the ${row.cores} cores of the server` : `to ${most}, as the tab Resources says`;
        const runners = row.cores ? `, ${row.count === 1 ? 'its' : 'each with its'} runners growing ${grow}` : '';
        const from = row.isAutomatic ? 'automatic' : row.own?.sandboxCount ? 'its own setting' : 'the setting of every server';
        return `${each}${runners} (${from})`;
    }

    /** What a row says of its idle minutes, in words. */
    idleTitle(row: ICapacityRow): string {
        const from = {
            server: 'its own setting',
            every: 'the setting of every server',
            default: 'the default of the server',
        }[row.idleFrom];
        return row.idle === 0 ? `Idle sandboxes stay (${from})` : `An idle sandbox goes after ${idleText(row.idle)} (${from})`;
    }

    /** The placeholder of the idle minutes of a server : what it runs with when nothing is typed. */
    serverIdlePlaceholder(row: ICapacityRow, own: ISandboxServerSettings): string {
        if (own.removeSandboxInactiveSinceMinutes === 0) return 'Never';
        if (this.serverNever(row, own)) return 'As every server · never';
        const every = this.capacity.idleMinutes ?? (this.overview?.servers?.[row.id]?.defaultIdleMinutes ?? this.defaultIdle);
        return `As every server · ${idleText(every)}`;
    }
}
