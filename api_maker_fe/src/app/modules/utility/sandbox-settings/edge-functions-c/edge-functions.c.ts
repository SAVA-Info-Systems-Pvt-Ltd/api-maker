import { Component, EventEmitter, Input, Output } from '@angular/core';
import { ISandboxFunctions, ISandboxFunctionsInfo, ISandboxFunctionsOverview, TFunctionsRunIn } from '../../../../interfaces/shared/models/ISandbox';

/** A number a person typed : nothing for an empty field, or for what is no number. */
export function numberOf(typed: any): number | null {
    if (typed === null || typed === undefined || typed === '') return null;
    const number = Number(typed);
    return isFinite(number) && number >= 0 ? number : null;
}

/** The settings of the functions as they are saved : only what is said, nothing when nothing is. */
export function functionsPayload(functions: ISandboxFunctions): ISandboxFunctions {
    const payload: ISandboxFunctions = {};
    if (functions?.runIn && functions.runIn !== 'automatic') payload.runIn = functions.runIn;
    for (const name of ['memoryMb', 'idleMinutes', 'sandboxMemoryMb', 'sandboxProcessors'] as const) {
        if (functions?.[name] !== null && functions?.[name] !== undefined) payload[name] = functions[name];
    }
    return payload;
}

/**
 * What the Edge Functions of the Supabase project of the account run in (`settings.sandbox.edgeFunctions`) : a sandbox of
 * Deno of their own, or processes of the server ; the memory and the idle time of each, and what the sandbox may take of
 * its server. Where they run now is said by the server.
 */
@Component({
    selector: 'app-edge-functions-c',
    templateUrl: './edge-functions.c.html',
    styleUrls: ['./edge-functions.c.scss'],
})
export class EdgeFunctionsC {
    /** What is edited, in place : the page saves it. */
    @Input() functions: ISandboxFunctions = {};
    /** The project of the account the server which answered runs : none, or not said yet. */
    @Input() overview: ISandboxFunctionsOverview | null = null;
    @Input() info: ISandboxFunctionsInfo;
    /** The image of Deno the sandbox is made from, as the languages of the page have it. */
    @Input() denoImage = '';
    /** The settings of Deno (its version, its Dockerfile) are asked for : they are on the tab of the languages. */
    @Output() denoSettings = new EventEmitter<void>();

    readonly ways: { key: TFunctionsRunIn; label: string; icon: string; hint: string }[] = [
        { key: 'automatic', label: 'Automatic', icon: 'fa-magic', hint: 'In a sandbox where Docker answers, else as processes of the server' },
        { key: 'sandbox', label: 'Sandbox', icon: 'fa-cube', hint: 'In a sandbox and nowhere else : without Docker they do not start' },
        { key: 'process', label: 'Process', icon: 'fa-microchip', hint: 'As processes of the server itself, each with the permissions below' },
    ];

    get way() {
        return this.ways.find(one => one.key === this.functions?.runIn) || this.ways[0];
    }

    /** `config.toml` of the project says it : what is chosen here does nothing. */
    get isFromConfig(): boolean {
        return !!this.overview?.fromConfig;
    }

    /** Whether they run in a sandbox of Docker, as it is chosen : its limits say something. */
    get hasSandbox(): boolean {
        return this.way.key !== 'process';
    }

    chooseWay(way: TFunctionsRunIn) {
        this.functions.runIn = way;
    }

    set(name: 'memoryMb' | 'idleMinutes' | 'sandboxMemoryMb' | 'sandboxProcessors', typed: any) {
        this.functions[name] = numberOf(typed);
    }

    get defaultIdle(): number {
        return this.info?.idleMinutes || 5;
    }

    get isNever(): boolean {
        return this.functions?.idleMinutes === 0;
    }

    toggleNever() {
        this.functions.idleMinutes = this.isNever ? null : 0;
    }

    get memoryOfSupabase(): number {
        return this.info?.memoryMbOfSupabase || 256;
    }

    get names(): string {
        return (this.overview?.functions || []).join(', ');
    }
}
