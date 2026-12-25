/**
 * What a sandbox may take of its server, as the Sandbox Settings page edits it (`settings.sandbox.resources`, and
 * `resources` of a runtime) : how the levels follow each other, what is refused, and how many runners fit. The backend works
 * them out the same way.
 */
import { ISandboxNeeds, ISandboxResources, ISandboxTaken } from '../../../interfaces/shared/models/ISandbox';

/** The name of one of the resources. */
export type TResource = 'memoryMb' | 'processors' | 'runners' | 'runnerMemoryMb' | 'sharedMemoryMb';

/** The resources, in the order they are shown and saved, each with the least and the most it can be besides 0. */
export const RESOURCES: { name: TResource; least: number; most: number; isWhole: boolean }[] = [
    { name: 'memoryMb', least: 128, most: 1048576, isWhole: true },
    { name: 'processors', least: 0.1, most: 1024, isWhole: false },
    { name: 'runners', least: 1, most: 256, isWhole: true },
    { name: 'runnerMemoryMb', least: 64, most: 1048576, isWhole: true },
    { name: 'sharedMemoryMb', least: 16, most: 65536, isWhole: true },
];

/** The shared memory Docker gives a container by itself, in MB. */
export const DOCKER_SHARED_MB = 64;

/** What a runtime needs when its server does not say it (one of before). */
const NEEDS_NOTHING: ISandboxNeeds = {
    memoryMb: 0,
    runnerMemoryMb: 0,
    eachMb: 256,
};

/** What a runtime needs : the runners are counted with it while none is named. */
const USUAL_NEEDS: ISandboxNeeds = {
    memoryMb: 128,
    runnerMemoryMb: 64,
    eachMb: 256,
};

/** A size to start from, for every runtime. */
export interface IResourceSize {
    key: string;
    label: string;
    memoryMb: number;
    processors: number;
    /** What it is for. */
    hint: string;
}

/** The sizes offered : no limit first, as an account starts. */
export const SIZES: IResourceSize[] = [
    {
        key: 'none',
        label: 'No limit',
        memoryMb: 0,
        processors: 0,
        hint: 'A sandbox can take all the memory and every processor of its server.',
    },
    {
        key: 'small',
        label: 'Small',
        memoryMb: 512,
        processors: 1,
        hint: '512 MB and 1 processor : small APIs on a small server.',
    },
    {
        key: 'medium',
        label: 'Medium',
        memoryMb: 1024,
        processors: 2,
        hint: '1 GB and 2 processors : a good start for most APIs.',
    },
    {
        key: 'large',
        label: 'Large',
        memoryMb: 4096,
        processors: 4,
        hint: '4 GB and 4 processors : reports, large files, a browser.',
    },
];

/** A number typed in a field : nothing for an empty field, or for what is no number. */
export function resourceOf(typed: any): number | null {
    if (typed === null || typed === undefined || typed === '') return null;
    const number = Number(typed);
    return isFinite(number) && number >= 0 ? number : null;
}

/** A number of MB as a person reads it : `512 MB`, `1.5 GB`. */
export function mbText(mb: number | null | undefined): string {
    if (mb === null || mb === undefined || !isFinite(mb)) return '';
    if (mb < 1024) return `${Math.round(mb)} MB`;
    const gb = mb / 1024;
    return `${Number.isInteger(gb * 4) ? gb : Number(gb.toFixed(1))} GB`;
}

/** A number of processors as a person reads it : `1 processor`, `1.5 processors`. */
export function processorsText(count: number | null | undefined): string {
    if (count === null || count === undefined || !isFinite(count)) return '';
    return `${Number(count.toFixed(2))} processor${count === 1 ? '' : 's'}`;
}

/** Whether a level says something of the resources. */
export function saysResources(resources: ISandboxResources | null | undefined): boolean {
    return RESOURCES.some(({ name }) => resources?.[name] !== null && resources?.[name] !== undefined);
}

/** The resources as they are saved : only what is said, in one order. Nothing when nothing is. */
export function cleanResources(resources: ISandboxResources | null | undefined): ISandboxResources | undefined {
    if (!saysResources(resources)) return undefined;
    const clean: ISandboxResources = {};
    for (const { name } of RESOURCES) {
        if (resources[name] !== null && resources[name] !== undefined) clean[name] = resources[name];
    }
    return clean;
}

/**
 * What a sandbox of a runtime may take : what the account says of the runtime (`own`), else of every one (`every`),
 * no less than the runtime needs, and no runner more than its sandbox. What the custom APIs of a group say of its sandboxes
 * (`group`) comes before both. Null for what nothing holds.
 */
export function effectiveOf(every: ISandboxResources, own: ISandboxResources | null | undefined, needs?: ISandboxNeeds, group?: ISandboxResources): Required<ISandboxResources> {
    const least = needs || NEEDS_NOTHING;
    const said = (name: TResource): number | null => (group?.[name] ?? own?.[name] ?? every?.[name] ?? 0) || null;
    const memoryMb = said('memoryMb') && Math.max(said('memoryMb'), least.memoryMb);
    let runnerMemoryMb = said('runnerMemoryMb') && Math.max(said('runnerMemoryMb'), least.runnerMemoryMb);
    if (runnerMemoryMb && memoryMb) runnerMemoryMb = Math.min(runnerMemoryMb, memoryMb);
    return {
        memoryMb,
        processors: said('processors'),
        runners: said('runners'),
        runnerMemoryMb,
        sharedMemoryMb: said('sharedMemoryMb'),
    };
}

/** The most runners a sandbox opens on a server with `cores` : what is said, else as many as it has cores and room for. */
export function mostRunners(resources: ISandboxResources, needs: ISandboxNeeds | undefined, cores: number): number {
    if (resources.runners) return resources.runners;
    let most = Math.max(1, cores || 1);
    if (resources.processors) most = Math.min(most, Math.ceil(resources.processors) * 2);
    if (resources.memoryMb) most = Math.min(most, Math.floor(resources.memoryMb / (resources.runnerMemoryMb || (needs || NEEDS_NOTHING).eachMb)));
    return Math.max(1, most);
}

/** The most runners a sandbox opens on a server with `cores`, with what every runtime may take. */
export function usualRunners(every: ISandboxResources, cores: number): number {
    return mostRunners(effectiveOf(every, null, USUAL_NEEDS), USUAL_NEEDS, cores);
}

/** Why resources can not be saved, in words : for every runtime, or for one (`label`, `needs`). Empty when they can. */
export function refusedResources(resources: ISandboxResources | null | undefined, label = '', needs?: ISandboxNeeds): string {
    const at = label ? `${label} : ` : '';
    const words: { [name in TResource]: string } = {
        memoryMb: 'the memory of a sandbox is a whole number of MB from 128, or empty.',
        processors: 'the processors of a sandbox are a number from 0.1 (1.5 is one and a half), or empty.',
        runners: 'the runners of a sandbox are a whole number from 1 to 256, or empty.',
        runnerMemoryMb: 'the memory of a runner is a whole number of MB from 64, or empty.',
        sharedMemoryMb: 'the shared memory of a sandbox is a whole number of MB from 16 to 65536, or empty.',
    };
    const said = (text: string) => (at ? at + text : text.charAt(0).toUpperCase() + text.slice(1));
    for (const { name, least, most, isWhole } of RESOURCES) {
        const value = resources?.[name];
        if (value === null || value === undefined || value === 0) continue;
        if (!isFinite(value) || value < least || value > most || (isWhole && !Number.isInteger(value))) return said(words[name]);
    }
    const { memoryMb, runnerMemoryMb } = resources || {};
    if (memoryMb && runnerMemoryMb && runnerMemoryMb > memoryMb) return said(`a runner can not have more memory (${mbText(runnerMemoryMb)}) than its sandbox (${mbText(memoryMb)}).`);
    if (needs && memoryMb && memoryMb < needs.memoryMb) return said(`a sandbox needs ${mbText(needs.memoryMb)} of memory at the least.`);
    if (needs && runnerMemoryMb && runnerMemoryMb < needs.runnerMemoryMb) return said(`a runner needs ${mbText(needs.runnerMemoryMb)} of memory at the least.`);
    return '';
}

/** Whether two levels hold a sandbox to the same : a sandbox which runs with other ones than its settings have now. */
export function sameResources(a: ISandboxResources | null | undefined, b: ISandboxResources | null | undefined): boolean {
    return RESOURCES.every(({ name }) => (a?.[name] || 0) === (b?.[name] || 0));
}

/** What a sandbox may take, in a few words : `1 GB · 2 processors`. Nothing for a sandbox nothing holds. */
export function resourcesText(resources: ISandboxResources | null | undefined): string {
    const parts: string[] = [];
    if (resources?.memoryMb) parts.push(mbText(resources.memoryMb));
    if (resources?.processors) parts.push(processorsText(resources.processors));
    if (resources?.runners) parts.push(`${resources.runners} runner${resources.runners === 1 ? '' : 's'}`);
    if (resources?.runnerMemoryMb) parts.push(`${mbText(resources.runnerMemoryMb)} a runner`);
    return parts.join(' · ');
}

/** What a sandbox takes now, in a few words, with what it may take : `312 MB of 1 GB`, `312 MB`. */
export function memoryText(taken: ISandboxTaken | null | undefined, resources: ISandboxResources | null | undefined): string {
    if (taken?.memoryMb === null || taken?.memoryMb === undefined) return '';
    return resources?.memoryMb ? `${mbText(taken.memoryMb)} of ${mbText(resources.memoryMb)}` : mbText(taken.memoryMb);
}
