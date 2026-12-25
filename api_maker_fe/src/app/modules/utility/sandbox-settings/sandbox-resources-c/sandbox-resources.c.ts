import { Component, EventEmitter, Input, Output } from '@angular/core';
import {
    ISandboxCatalog,
    ISandboxNeeds,
    ISandboxOutOfMemory,
    ISandboxOverview,
    ISandboxOverviewEnvironment,
    ISandboxOverviewGroup,
    ISandboxResources,
    ISandboxRunning,
} from '../../../../interfaces/shared/models/ISandbox';
import {
    DOCKER_SHARED_MB,
    effectiveOf,
    IResourceSize,
    mbText,
    memoryText,
    mostRunners,
    processorsText,
    resourceOf,
    sameResources,
    saysResources,
    SIZES,
    TResource,
    usualRunners,
} from '../sandbox-resources';

/** What the sandboxes of a runtime take on the server which answered : of all of them together, and of the fullest one. */
export interface IResourceUse {
    sandboxes: number;
    /** What the fullest one holds and may hold, the most it held, in MB. */
    memoryMb: number | null;
    mostMb: number | null;
    peakMb: number | null;
    /** How full it is, in percent : null for one nothing holds. */
    percent: number | null;
    /** The processors all of them take now. */
    processors: number | null;
    /** A sandbox runs with other resources than the settings have : its next request gives its place to a new one. */
    isOld: boolean;
}

/** A runtime, or a group of separate sandboxes, as the table shows it. */
export interface IResourceRow {
    /** What tells it from the others : its runtime, or the key of the group. */
    key: string;
    /** The runtime : `node`, `bun`. */
    runtime: string;
    label: string;
    language: string;
    logo: string;
    /** What the custom APIs of a group say of its sandboxes : they are edited there. Null for a runtime. */
    group: ISandboxResources | null;
    /** The sandboxes of it the server which answered runs at most. */
    sandboxCount: number;
    needs: ISandboxNeeds | undefined;
    /** What the account says for it alone, while it has some of its own. */
    own: ISandboxResources | null;
    /** What a sandbox of it may take, with what every runtime has and no less than it needs. */
    effective: ISandboxResources;
    /** The most runners a sandbox opens on the server which answered. */
    runners: number;
    /** What every runtime has is less than it needs : it gets what it needs. */
    isRaised: boolean;
    /** Code of it runs, or ran : its sandboxes count for what the server gives. */
    isUsed: boolean;
    use: IResourceUse | null;
    /** How often its code ran out of memory in the last week, on every server, and when last. */
    outOfMemory: ISandboxOutOfMemory | null;
}

/**
 * What a sandbox may take of its server : its memory, its processors, how many runners it opens and what each of them may
 * take. For every runtime (`settings.sandbox.resources`), and for some of them alone (`resources` of a runtime). The table
 * shows what the sandboxes take now beside it, and the groups of separate sandboxes, whose custom APIs say what they may
 * take. The tab Resources of the Sandbox Settings page : the page saves what it edits.
 */
@Component({
    selector: 'app-sandbox-resources-c',
    templateUrl: './sandbox-resources.c.html',
    styleUrls: ['./sandbox-resources.c.scss'],
})
export class SandboxResourcesC {
    readonly SIZES = SIZES;
    readonly DOCKER_SHARED_MB = DOCKER_SHARED_MB;
    readonly mbText = mbText;
    readonly processorsText = processorsText;

    /** What every runtime may take : changed in place. */
    @Input() every: ISandboxResources = {};
    /** What some runtimes may take of their own, by their names : changed in place. */
    @Input() own: { [runtime: string]: ISandboxResources | null } = {};
    @Input() catalog: ISandboxCatalog;
    /** The servers, and the sandboxes which run. Null while they are asked. */
    @Input() overview: ISandboxOverview = null;
    /** The sandboxes of a runtime the account runs at most on the server which answered. */
    @Input() sandboxCount = 1;
    /** The person asks for the servers to be asked again. */
    @Output() refresh = new EventEmitter<void>();

    /** The rows as they were made last, and what they were made of : made again only when that changed. */
    private made: { key: string; overview: ISandboxOverview; rows: IResourceRow[] } = {
        key: '',
        overview: undefined,
        rows: [],
    };

    // ───────────────────────────────── every runtime ─────────────────────────────────

    set(name: TResource, typed: any) {
        this.every[name] = resourceOf(typed) || 0;
    }

    /** One more or one less runner : below 1 is automatic. */
    stepRunners(of: ISandboxResources, delta: number) {
        of.runners = Math.min(256, Math.max(0, (of.runners || 0) + delta));
    }

    /** The size every runtime has : none of them for numbers of their own. */
    get size(): IResourceSize | undefined {
        return SIZES.find(size => size.memoryMb === (this.every.memoryMb || 0) && size.processors === (this.every.processors || 0));
    }

    /** Every runtime gets a size : the memory and the processors of a sandbox. The runners stay as they are. */
    chooseSize(size: IResourceSize) {
        this.every.memoryMb = size.memoryMb;
        this.every.processors = size.processors;
    }

    /** The cores of the server which answered, and its memory in MB : null while they are not known. */
    get cores(): number | null {
        return this.overview?.cores ?? null;
    }

    get serverMemoryMb(): number | null {
        return this.overview?.servers?.[this.overview?.server]?.memoryMb ?? null;
    }

    /** What the automatic number of runners is, with what is typed now. */
    get runnersHint(): string {
        if (this.every.runners) return `Up to ${this.every.runners} runner${this.every.runners === 1 ? '' : 's'} in each sandbox`;
        if (!this.cores) return 'As many as the server has CPU cores, and the sandbox has room for';
        const room = this.every.memoryMb || this.every.processors ? 'what the sandbox has room for' : 'its CPU cores';
        return `Up to ${usualRunners(this.every, this.cores)} on this server : ${room}`;
    }

    // ───────────────────────────────── each runtime ─────────────────────────────────

    /** Every runtime, then the groups of separate sandboxes. */
    get rows(): IResourceRow[] {
        const key = JSON.stringify([this.every, this.own, this.sandboxCount, (this.catalog?.families || []).length]);
        if (key === this.made.key && this.overview === this.made.overview) return this.made.rows;
        const rows: IResourceRow[] = [];
        const count = Math.max(1, this.sandboxCount || 1);
        for (const family of this.catalog?.families || []) {
            for (const runtime of family.runtimes) {
                const environment = this.environmentOf(runtime.name);
                const own = this.own[runtime.name] || null;
                const effective = effectiveOf(this.every, own, runtime.needs);
                rows.push({
                    key: runtime.name,
                    runtime: runtime.name,
                    label: runtime.label,
                    language: family.label,
                    logo: runtime.name,
                    group: null,
                    sandboxCount: count,
                    needs: runtime.needs,
                    own,
                    effective,
                    runners: mostRunners(effective, runtime.needs, this.cores),
                    isRaised: !own?.memoryMb && !!this.every.memoryMb && effective.memoryMb > this.every.memoryMb,
                    isUsed: !!environment && (environment.needed !== false || !!environment.sandboxes?.length),
                    use: this.useOf(environment),
                    outOfMemory: this.outOfMemoryOf(environment),
                });
            }
        }
        for (const group of this.overview?.groups || []) {
            const of = rows.find(row => row.key === group.runtime);
            const said = group.own || {};
            const effective = effectiveOf(this.every, of?.own, of?.needs, said);
            rows.push({
                key: group.key,
                runtime: group.runtime,
                label: group.name,
                language: of?.label || group.runtime,
                logo: group.runtime,
                group: said,
                sandboxCount: group.sandboxCount || count,
                needs: of?.needs,
                own: null,
                effective,
                runners: mostRunners(effective, of?.needs, this.cores),
                isRaised: !said.memoryMb && !!of?.isRaised,
                isUsed: true,
                use: this.useOf(group),
                outOfMemory: this.outOfMemoryOf(group),
            });
        }
        this.made = {
            key,
            overview: this.overview,
            rows,
        };
        return rows;
    }

    private environmentOf(runtime: string): ISandboxOverviewEnvironment | undefined {
        return (this.overview?.environments || []).find(o => o.runtime === runtime && (o.key ?? runtime) === runtime);
    }

    /** What the sandboxes of a runtime take on the server which answered. Null when none runs. */
    private useOf(environment: ISandboxOverviewEnvironment | ISandboxOverviewGroup | undefined): IResourceUse | null {
        const running = environment?.sandboxes || [];
        if (!running.length) return null;
        const share = (o: ISandboxRunning) => (o.resources?.memoryMb ? (o.taken?.memoryMb || 0) / o.resources.memoryMb : 0);
        const fullest = [...running].sort((a, b) => share(b) - share(a) || (b.taken?.memoryMb || 0) - (a.taken?.memoryMb || 0))[0];
        const said = running.filter(o => o.taken?.processors !== undefined);
        const mostMb = fullest.resources?.memoryMb || null;
        return {
            sandboxes: running.length,
            memoryMb: fullest.taken?.memoryMb ?? null,
            mostMb,
            peakMb: fullest.taken?.peakMb ?? null,
            percent: mostMb && fullest.taken?.memoryMb !== undefined ? Math.min(100, Math.round((fullest.taken.memoryMb / mostMb) * 100)) : null,
            processors: said.length ? Number(said.reduce((sum, o) => sum + o.taken.processors, 0).toFixed(2)) : null,
            isOld: running.some(o => !!o.resources && !sameResources(o.resources, environment.resources)),
        };
    }

    /** How often the code of a runtime or of a group ran out of memory in the last week, on every server together. */
    private outOfMemoryOf(environment: ISandboxOverviewEnvironment | ISandboxOverviewGroup | undefined): ISandboxOutOfMemory | null {
        const said = Object.values(environment?.outOfMemory || {});
        if (!said.length) return null;
        const last = said.reduce((a, b) => (b.at > a.at ? b : a));
        return {
            times: said.reduce((sum, o) => sum + (o.times || 0), 0),
            at: last.at,
            why: last.why,
        };
    }

    trackByKey(index: number, row: IResourceRow) {
        return row.key;
    }

    /** What stands under the pointer on the name of a row : the language of a runtime, or what a group is. */
    nameTitle(row: IResourceRow): string {
        return row.group ? `The group '${row.label}' of separate sandboxes, on ${row.language} : its custom APIs name it in enableSeparateSandboxForThis` : row.language || row.label;
    }

    /** Whether a level says something of a resource. */
    private says(level: ISandboxResources | null | undefined, name: TResource): boolean {
        return level?.[name] !== null && level?.[name] !== undefined;
    }

    /** A runtime has resources of its own, which start as nothing said : each field shows what every runtime has until a
     * number is typed. Or the ones of every runtime again. */
    setOwn(row: IResourceRow, on: boolean) {
        if (on === !!this.own[row.runtime]) return;
        this.own[row.runtime] = on ? {} : null;
    }

    setOf(row: IResourceRow, name: TResource, typed: any) {
        this.own[row.runtime] = this.own[row.runtime] || {};
        this.own[row.runtime][name] = resourceOf(typed);
    }

    /** What a field of a runtime says while nothing is typed in it : what it has from every one. */
    placeholder(row: IResourceRow, name: TResource): string {
        const value = effectiveOf(this.every, null, row.needs)[name];
        const nothing: { [name in TResource]?: string } = {
            runners: 'Auto',
            runnerMemoryMb: 'As its sandbox',
            sharedMemoryMb: `${DOCKER_SHARED_MB}`,
        };
        return value ? `${value}` : nothing[name] || 'No limit';
    }

    /** What a row says of a number, for the title of its cell. */
    title(row: IResourceRow, name: TResource): string {
        const value = row.effective[name];
        const ofRuntime = row.group && this.says(this.own[row.runtime], name);
        const from = this.says(row.group, name)
            ? 'set in its custom APIs'
            : ofRuntime
            ? `the setting of ${row.language}`
            : this.says(row.own, name)
            ? 'its own setting'
            : 'the setting of every runtime';
        if (name === 'runners') {
            const count = `Up to ${row.runners} runner${row.runners === 1 ? '' : 's'} on this server`;
            return value ? `${count} (${from})` : `${count} : automatic, as many as it has CPU cores and the sandbox has room for`;
        }
        if (!value) return name === 'sharedMemoryMb' ? `The ${DOCKER_SHARED_MB} MB of Docker` : name === 'runnerMemoryMb' ? 'As much as its sandbox has' : `No limit (${from})`;
        if (name === 'memoryMb' && row.isRaised) return `${mbText(value)} : the least ${row.group ? row.language : row.label} runs in. Every runtime has ${mbText(this.every.memoryMb)}`;
        return `${name === 'processors' ? processorsText(value) : mbText(value)} (${from})`;
    }

    /** What the sandboxes of a row take, in words. */
    useTitle(row: IResourceRow): string {
        const use = row.use;
        if (!use) return 'No sandbox of it runs on this server';
        const parts = [`${use.sandboxes} sandbox${use.sandboxes === 1 ? '' : 'es'} on this server`];
        const memory = memoryText({ memoryMb: use.memoryMb ?? undefined }, { memoryMb: use.mostMb });
        if (memory) parts.push(`${use.sandboxes > 1 ? 'the fullest one holds' : 'it holds'} ${memory}`);
        if (use.peakMb) parts.push(`${mbText(use.peakMb)} at the most since it started`);
        if (use.processors !== null) parts.push(`${processorsText(use.processors)} in use`);
        if (use.isOld) parts.push('new limits hold from its next request on');
        return parts.join('\n');
    }

    outOfMemoryTitle(told: ISandboxOutOfMemory): string {
        return `Ran out of memory ${told.times} time${told.times === 1 ? '' : 's'} in the last 7 days, last on ${new Date(told.at).toLocaleString()}\n${told.why}`;
    }

    /** Whether custom APIs of the account name groups of separate sandboxes. */
    get hasGroups(): boolean {
        return !!this.overview?.groups?.length;
    }

    /** Whether any runtime says something of its own. */
    get hasOwn(): boolean {
        return Object.values(this.own || {}).some(o => saysResources(o));
    }

    // ───────────────────────────────── what the server gives ─────────────────────────────────

    /**
     * The most memory the sandboxes of the account can take on the server which answered : of each runtime code runs on
     * and of each group, as many sandboxes as it runs at most (`sandboxes`, `of` : `2 runtimes and 1 group`).
     * `unlimited` : the ones nothing holds.
     */
    get budget(): { mostMb: number; sandboxes: number; of: string; unlimited: string[]; percent: number | null; isOver: boolean } | null {
        const used = this.rows.filter(row => row.isUsed);
        if (!used.length) return null;
        const held = used.filter(row => row.effective.memoryMb);
        const mostMb = held.reduce((sum, row) => sum + row.effective.memoryMb * row.sandboxCount, 0);
        const server = this.serverMemoryMb;
        const groups = held.filter(row => row.group).length;
        const runtimes = held.length - groups;
        const counted = (count: number, name: string) => (count ? [`${count} ${name}${count === 1 ? '' : 's'}`] : []);
        return {
            mostMb,
            sandboxes: held.reduce((sum, row) => sum + row.sandboxCount, 0),
            of: [...counted(runtimes, 'runtime'), ...counted(groups, 'group')].join(' and '),
            unlimited: used.filter(row => !row.effective.memoryMb).map(row => row.label),
            percent: server ? Math.min(100, Math.round((mostMb / server) * 100)) : null,
            isOver: !!server && mostMb > server,
        };
    }
}
