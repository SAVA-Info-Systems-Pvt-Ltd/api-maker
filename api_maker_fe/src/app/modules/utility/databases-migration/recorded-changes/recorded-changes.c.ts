import { DatePipe, NgClass, NgFor, NgIf } from '@angular/common';
import { ChangeDetectorRef, Component, EventEmitter, Output } from '@angular/core';
import { IRecordedChangeStates } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { TooltipModule } from 'primeng/tooltip';
import { InstanceS } from 'src/app/services/models/instance.s';
import {
    IRecordedChangeRow,
    IRecordedChanges,
    MigrationRecorderS,
    RECORDED_OPERATION_WORDS,
} from 'src/app/services/models/migration-recorder.s';
import { IStatementToken, statementDialect, statementTokens, TStatementDialect } from './statement-tokens';

/** What became of a change on this server, in words and colours. */
export interface IChangeState {
    label: string;
    tone: 'on' | 'warn' | 'bad' | 'info';
    icon: string;
    detail: string;
}

/** What became of a change here, as the list shows it. */
export function stateOf(change: IRecordedChangeRow): IChangeState {
    const here = change.here;
    if (!here) {
        return { label: 'Waits to be made here', tone: 'warn', icon: 'far fa-clock', detail: 'The next run of the script makes it on this server.' };
    }
    if (here.status === 'FAILED') {
        const ran = here.statementsRan ? ` ${here.statementsRan} of its statements ran : the next run starts after them.` : '';
        return { label: 'Failed here', tone: 'bad', icon: 'fas fa-times-circle', detail: `${here.error || 'It failed.'}${ran}` };
    }
    if (here.how === 'MARKED') return { label: 'Taken as made here', tone: 'info', icon: 'fas fa-marker', detail: 'Someone said this server has it already : its statements do not run here again, and what it makes is made again if it goes missing.' };
    if (here.how === 'FOUND') return { label: 'Found here', tone: 'on', icon: 'fas fa-check-circle', detail: 'A run of the script found what it makes on this server already : nothing ran.' };
    if (here.how === 'RECORDED_HERE') return { label: 'Made here', tone: 'on', icon: 'fas fa-check-circle', detail: 'The panel of this server made it, and recorded it.' };
    return { label: 'Made here', tone: 'on', icon: 'fas fa-check-circle', detail: `A run of the script made it${here.millis ? ` in ${Math.round(here.millis)} ms` : ''}.` };
}

/** The statements of a change, each one text : the lines of a statement written as a list joined again. */
export function statementTexts(change: IRecordedChangeRow): string[] {
    return (change.statements || []).map(statement => Array.isArray(statement) ? statement.join('\n') : String(statement ?? ''));
}

/** A statement of a change as the dialog shows it : its text, and its pieces coloured as its language. */
export interface IStatementView {
    text: string;
    dialect: TStatementDialect;
    tokens: IStatementToken[];
}

/** The statements of a change as the dialog shows them. */
export function statementViews(change: IRecordedChangeRow): IStatementView[] {
    return statementTexts(change).map((text) => {
        const dialect = statementDialect(text);
        return { text, dialect, tokens: statementTokens(text, dialect) };
    });
}

/** A time the server answers (a text, a number, `{ $date }`), as a text of ISO 8601 : nothing when it is none. */
function isoOf(time: any): string | undefined {
    const value = time && typeof time === 'object' && '$date' in time ? time.$date : time;
    if (value === null || value === undefined || value === '') return undefined;
    const date = new Date(typeof value === 'object' && '$numberLong' in value ? Number(value.$numberLong) : value);
    return isNaN(date.getTime()) ? undefined : date.toISOString();
}

/**
 * What became of each change of a script on this server, by its id : the editor of the script marks each change of
 * its list with it (`MonacoEditorProxy.setRecordedChanges`).
 */
export function recordedStatesOf(data: IRecordedChanges): IRecordedChangeStates {
    const states: IRecordedChangeStates = {};
    for (const change of data?.changes || []) {
        if (!change?.id) continue;
        const state = stateOf(change);
        states[change.id] = { tone: state.tone, label: state.label, detail: state.detail, at: isoOf(change.here?.at) };
    }
    return states;
}

/** What a change of a database, or of an index, holds in place of statements : its design, as JSON. */
export function designText(change: IRecordedChangeRow): string {
    const shown: any = {};
    for (const key of ['original', 'design', 'index']) if (change[key]) shown[key] = change[key];
    if (change.force) shown.force = true;
    return Object.keys(shown).length ? JSON.stringify(shown, null, 2) : '';
}

/**
 * The changes the panel recorded into a migration script, each with what became of it on this server : made here,
 * waiting, failed (with the error of the database), or taken as made. A change can be taken as made here (it was made
 * by hand), made again on the next run, or taken out of the script (the servers which did not make it never will).
 */
@Component({
    selector: 'app-recorded-changes',
    standalone: true,
    imports: [NgIf, NgFor, NgClass, DatePipe, TooltipModule, ProgressSpinnerModule],
    templateUrl: './recorded-changes.c.html',
    styleUrls: ['./recorded-changes.c.scss'],
})
export class RecordedChangesC {
    /** Something of the script changed : the list of scripts is read again. */
    @Output() changed = new EventEmitter<void>();

    readonly modalId = 'idRecordedChanges';
    readonly stateOf = stateOf;
    readonly statementTexts = statementTexts;
    readonly designText = designText;

    script = '';
    scriptId = '';
    data: IRecordedChanges = null;
    loading = false;
    working = false;
    open = new Set<string>();
    /** The statements of each change as they are shown, by its id : read once per load of the list. */
    private views = new Map<string, IStatementView[]>();

    constructor(
        private recorderS: MigrationRecorderS,
        private instanceS: InstanceS,
        private ns: NotificationCS,
        private confirmationService: ConfirmationService,
        private generalS: GeneralCS,
        private cd: ChangeDetectorRef,
    ) {
    }

    async show(script: string, scriptId: string) {
        this.script = script;
        this.scriptId = scriptId;
        this.data = null;
        this.open.clear();
        this.views.clear();
        $(`#${this.modalId}`).modal('show');
        await this.load();
    }

    hide() {
        $(`#${this.modalId}`).modal('hide');
    }

    async load() {
        this.loading = true;
        this.cd.detectChanges();
        try {
            this.data = await this.recorderS.changes(this.script);
            this.views.clear();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, `The recorded changes of ${this.script} could not be read.`);
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }

    get changes(): IRecordedChangeRow[] {
        return this.data?.changes || [];
    }

    get made(): number {
        return this.changes.filter(change => change.here?.status === 'APPLIED').length;
    }

    words(change: IRecordedChangeRow) {
        return RECORDED_OPERATION_WORDS[change.operation] || { label: change.operation, icon: 'fas fa-circle' };
    }

    /** Where a change is : `mysql8 › inventory › orders`. */
    where(change: IRecordedChangeRow): string {
        return [change.instance, change.database, change.table].filter(Boolean).join(' › ');
    }

    toggle(change: IRecordedChangeRow) {
        if (this.open.has(change.id)) this.open.delete(change.id);
        else this.open.add(change.id);
    }

    /** The statements of a change, coloured as their language. */
    viewsOf(change: IRecordedChangeRow): IStatementView[] {
        let views = this.views.get(change.id);
        if (!views) {
            views = statementViews(change);
            this.views.set(change.id, views);
        }
        return views;
    }

    /** A statement to run by hand on a server : made there, the change is then taken as made there. */
    async copy(text: string) {
        if (await this.generalS.copyToClipboard(text)) this.ns.showSuccess('The statement is copied.');
        else this.ns.showWarning('The statement could not be copied : select it and copy it.');
    }

    private async act(work: () => Promise<any>, done: string) {
        this.working = true;
        this.cd.detectChanges();
        try {
            await work();
            this.ns.showSuccess(done);
            this.changed.emit();
            await this.load();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to change the recorded changes.');
        } finally {
            this.working = false;
            this.cd.detectChanges();
        }
    }

    /** The change was made on this server by hand : a run here skips it. */
    markMade(change: IRecordedChangeRow) {
        this.act(() => this.recorderS.mark(this.script, [change.id], true), 'Taken as made on this server : a run here skips it.').then();
    }

    /** The next run of the script makes the change here again. */
    markNotMade(change: IRecordedChangeRow) {
        this.confirmationService.confirm({
            header: 'Make it again here ?',
            icon: 'pi pi-exclamation-triangle',
            message: `The next run of ${this.script} on this server runs "${this.escape(change.summary || change.id)}" again. Its statements may fail on what is there already.`,
            acceptLabel: 'Make it again',
            rejectLabel: 'Cancel',
            accept: () => this.act(() => this.recorderS.mark(this.script, [change.id], false), 'The next run makes it here again.'),
        });
    }

    /** Every change waiting here, taken as made. */
    markAllMade() {
        const waiting = this.changes.filter(change => change.here?.status !== 'APPLIED').map(change => change.id);
        if (!waiting.length) return;
        this.confirmationService.confirm({
            header: 'Take them as made here ?',
            icon: 'pi pi-exclamation-triangle',
            message: `${waiting.length} change${waiting.length === 1 ? '' : 's'} of ${this.script} will not run on this server : do it when this server has them already.`,
            acceptLabel: 'Take as made',
            rejectLabel: 'Cancel',
            accept: () => this.act(() => this.recorderS.mark(this.script, waiting, true), 'Taken as made on this server.'),
        });
    }

    /** Takes a change out of the script : the servers which did not make it never will. */
    takeOut(change: IRecordedChangeRow) {
        this.confirmationService.confirm({
            header: 'Take the change out ?',
            icon: 'pi pi-exclamation-triangle',
            message: `"${this.escape(change.summary || change.id)}" leaves ${this.script} : the servers which did not make it yet never will. What it made on this server stays.`,
            acceptLabel: 'Take it out',
            rejectLabel: 'Cancel',
            accept: () => this.act(() => this.recorderS.removeChange(this.script, change.id), 'The change is out of the script.'),
        });
    }

    /** Runs the script here : the changes waiting here are made, in order. */
    runHere() {
        this.act(() => this.instanceS.executeDataMigrationScript<any>(this.scriptId), `${this.script} ran on this server.`).then();
    }

    private escape(text: string): string {
        return (text || '').replace(/[&<>"']/g, character => ({
            '&': '&amp;',
            '<': '&lt;',
            '>': '&gt;',
            '"': '&quot;',
            '\'': '&#39;',
        })[character]);
    }
}
