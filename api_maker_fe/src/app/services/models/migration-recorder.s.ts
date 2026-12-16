import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { BehaviorSubject, Subject } from 'rxjs';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { IUser } from '../../interfaces/shared/models/IUser';

/** What the panel did to a table, a collection, an index or a database, as a recorded change says it. */
export type TRecordedOperation =
    'CREATE_TABLE'
    | 'ALTER_TABLE'
    | 'DROP_TABLE'
    | 'RUN_SCRIPT'
    | 'CREATE_DATABASE'
    | 'ALTER_DATABASE'
    | 'DROP_DATABASE'
    | 'CREATE_INDEX'
    | 'DROP_INDEX';

/** A migration script a change can go into (`migration-recorder/scripts`). */
export interface IRecorderScript {
    _id: string;
    name: string;
    label: string;
    order: number;
    active: boolean;
    /** The language of its code : changes are recorded into TypeScript. */
    language: string;
    /** It holds the region of the recorded changes. */
    recorder: boolean;
    /** How many changes it holds. */
    changes: number;
    /** How many of them this server has not made yet. */
    pending: number;
    /** A change can go into it ; else `why` says why not. */
    canRecord: boolean;
    why?: string;
    /** It ran on this server. */
    executedHere: boolean;
    lastRecordedAt?: string;
}

/** Where the changes of the panel go : nowhere, into a script there is, or into a new one. */
export interface IRecorderChoice {
    mode: 'off' | 'script' | 'new';
    /** The script, for `script`. */
    script?: string;
    /** The name and the label of the new script, for `new`. Empty : one is suggested for each change. */
    newName?: string;
    newLabel?: string;
}

/** Where a change went, as the pages which make changes answer. */
export interface IRecorded {
    script: string;
    scriptId: string;
    /** The script was made for this change. */
    created: boolean;
    changeId: string;
    summary: string;
    /** How many changes the script holds now. */
    changes: number;
}

/** What a page which makes a change answers about its recording. */
export interface IRecordAnswer {
    recorded?: IRecorded;
    /** Why the change is not in the script : the change itself was made. */
    recordError?: string;
    /** Nothing to record : the statements which ran only read. */
    recordSkipped?: string;
}

/** What the body of a page which makes a change says of its recording (`record`). */
export interface IRecordRequest {
    script?: string;
    newScript?: { name: string; label?: string };
    operation?: TRecordedOperation;
    table?: string;
    summary?: string;
}

/** What became of a change on this server, as the recorder noted it. */
export interface IRecordedChangeHere {
    status: 'APPLIED' | 'FAILED';
    how: 'RECORDED_HERE' | 'RUN' | 'MARKED' | 'FOUND';
    at?: any;
    millis?: number;
    error?: string;
    server?: string;
    statementsRan?: number;
}

/** A change of a script, with what became of it here (`migration-recorder/changes`). */
export interface IRecordedChangeRow {
    id: string;
    operation: TRecordedOperation;
    summary?: string;
    instance: string;
    database?: string;
    table?: string;
    statements?: (string | string[])[];
    atomic?: boolean;
    design?: any;
    original?: any;
    index?: any;
    force?: boolean;
    recordedAt?: string;
    recordedBy?: string;
    /** Nothing : this server never made it. */
    here: IRecordedChangeHere | null;
}

export interface IRecordedChanges {
    script: string;
    scriptId: string;
    label: string;
    recorder: boolean;
    changes: IRecordedChangeRow[];
    /** How many changes wait to be made on this server. */
    pending: number;
    /** What is wrong with the region of the script. */
    error?: string;
}

/** The words of an operation, for the lists. */
export const RECORDED_OPERATION_WORDS: { [operation in TRecordedOperation]: { label: string; icon: string } } = {
    CREATE_TABLE: { label: 'Create table', icon: 'fas fa-plus-square' },
    ALTER_TABLE: { label: 'Change table', icon: 'fas fa-pen-square' },
    DROP_TABLE: { label: 'Remove table', icon: 'fas fa-minus-square' },
    RUN_SCRIPT: { label: 'Run script', icon: 'fas fa-terminal' },
    CREATE_DATABASE: { label: 'Create database', icon: 'fas fa-database' },
    ALTER_DATABASE: { label: 'Change database', icon: 'fas fa-database' },
    DROP_DATABASE: { label: 'Remove database', icon: 'fas fa-database' },
    CREATE_INDEX: { label: 'Create index', icon: 'fas fa-sort-amount-down' },
    DROP_INDEX: { label: 'Remove index', icon: 'fas fa-sort-amount-down' },
};

/** The letters a name of a migration script takes (`[a-zA-Z0-9_ -]`). */
const NAME = /^[a-zA-Z0-9_ -]+$/;

/** Why a name can not be the one of a new script, or nothing. */
export function scriptNameProblem(name: string, taken: string[] = []): string {
    const trimmed = (name || '').trim();
    if (!trimmed) return 'Name the new migration script.';
    if (trimmed.length > 100) return 'The name of a migration script is 100 letters at most.';
    if (!NAME.test(trimmed)) return 'Only letters, digits, spaces, _ and - : [a-zA-Z0-9_ -].';
    if (taken.includes(trimmed)) return `A script named ${trimmed} is there already : choose it in the list.`;
    return '';
}

/** A name for a new script, from what a change does : `create_orders`, `remove_database_shop`. Never one in `taken`. */
export function suggestedScriptName(operation: TRecordedOperation, about: string, taken: string[] = [], now = new Date()): string {
    const verbs: { [operation in TRecordedOperation]: string } = {
        CREATE_TABLE: 'create',
        ALTER_TABLE: 'change',
        DROP_TABLE: 'remove',
        RUN_SCRIPT: 'script',
        CREATE_DATABASE: 'create_database',
        ALTER_DATABASE: 'change_database',
        DROP_DATABASE: 'remove_database',
        CREATE_INDEX: 'index',
        DROP_INDEX: 'remove_index',
    };
    const pad = (n: number) => String(n).padStart(2, '0');
    const day = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}`;
    const plain = (about || '').replace(/^[^.]*\./, '').replace(/[^a-zA-Z0-9_-]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 60);
    const base = operation === 'RUN_SCRIPT' || !plain ? `${verbs[operation]}_${day}` : `${verbs[operation]}_${plain}`;
    let name = base;
    for (let n = 2; taken.includes(name); n++) name = `${base}_${n}`;
    return name;
}

/**
 * The migration recorder of the panel : what is done to tables, collections, indexes and databases goes into a
 * migration script, so every other server makes the same changes when it deploys the project.
 *
 * Where changes go is chosen once and kept (per account, in this browser) : every dialog which makes a change starts
 * with it, and a change recorded into a new script makes that script the one of the next changes. The pages which make
 * a change are sent `record` ([`bodyOf`]) ; what they answer is told to the person ([`told`]).
 */
@Injectable({ providedIn: 'root' })
export class MigrationRecorderS {
    readonly choice$ = new BehaviorSubject<IRecorderChoice>({ mode: 'new' });
    /** A change was recorded : lists of scripts and counters read again. */
    readonly recorded$ = new Subject<IRecorded>();
    private listed: Promise<IRecorderScript[]> = null;
    private keyOfChoice = '';

    constructor(
        private http: HttpClient,
        private authCS: AuthCS<IUser>,
        private ns: NotificationCS,
    ) {
    }

    private url(page: string): string {
        return `${environment.BE_HOST_PORT_SITES}/instances/${this.authCS.getUserPath()}/migration-recorder/${page}`;
    }

    // <editor-fold desc="The choice">

    /** The key the choice of the account is kept under in this browser. */
    private get storageKey(): string {
        let user = '';
        try {
            user = this.authCS.getUserId() || '';
        } catch (_e) {
            user = '';
        }
        return `am-migration-recorder:${user}`;
    }

    /** Where changes go now : read once per account from this browser. */
    get choice(): IRecorderChoice {
        const key = this.storageKey;
        if (key !== this.keyOfChoice) {
            this.keyOfChoice = key;
            let kept: IRecorderChoice = null;
            try {
                kept = JSON.parse(localStorage.getItem(key) || 'null');
            } catch (_e) {
                kept = null;
            }
            this.choice$.next(kept && ['off', 'script', 'new'].includes(kept.mode) ? kept : { mode: 'new' });
        }
        return this.choice$.value;
    }

    set choice(choice: IRecorderChoice) {
        const kept: IRecorderChoice = { mode: choice.mode };
        if (choice.mode === 'script') kept.script = choice.script;
        if (choice.mode === 'new') {
            if (choice.newName) kept.newName = choice.newName.trim();
            if (choice.newLabel) kept.newLabel = choice.newLabel.trim();
        }
        this.keyOfChoice = this.storageKey;
        try {
            localStorage.setItem(this.keyOfChoice, JSON.stringify(kept));
        } catch (_e) {
            // A browser which keeps nothing forgets the choice with the page.
        }
        this.choice$.next(kept);
    }

    /** Whether changes are recorded at all. */
    get recording(): boolean {
        return this.choice.mode !== 'off';
    }

    /**
     * The `record` of the body of a page which makes a change, for a choice : nothing when changes are not recorded.
     * `about.table` is the table of the change ; `about.name` what a new script is named after when that is no table
     * (a database).
     */
    bodyOf(choice: IRecorderChoice, operation: TRecordedOperation, about: { table?: string; summary?: string; name?: string } = {}, taken?: string[]): IRecordRequest {
        if (!choice || choice.mode === 'off') return undefined;
        const record: IRecordRequest = { operation };
        if (choice.mode === 'script') {
            if (!choice.script) return undefined;
            record.script = choice.script;
        } else {
            const known = taken || this.known;
            const name = (choice.newName || '').trim() || suggestedScriptName(operation, about.name || about.table || '', known);
            record.newScript = { name, label: (choice.newLabel || '').trim() || undefined };
        }
        if (about.table) record.table = about.table;
        if (about.summary) record.summary = about.summary.slice(0, 300);
        return record;
    }

    // </editor-fold>

    // <editor-fold desc="What the server says">

    /** The names of the scripts the last list said : a suggested name is none of them. */
    private known: string[] = [];

    /** The scripts a change can go into : read once, again after a change is recorded or when `fresh`. */
    scripts(fresh = false): Promise<IRecorderScript[]> {
        if (!this.listed || fresh) {
            this.listed = this.http.post<IAPIResponse<IRecorderScript[]>>(this.url('scripts'), {}).toPromise()
                .then((res) => {
                    const scripts = res.data || [];
                    this.known = scripts.map(script => script.name);
                    return scripts;
                })
                .catch((e) => {
                    this.listed = null;
                    throw e;
                });
        }
        return this.listed;
    }

    /** The changes of a script, with what became of each on this server. */
    async changes(script: string): Promise<IRecordedChanges> {
        const res = await this.http.post<IAPIResponse<IRecordedChanges>>(this.url('changes'), { script }).toPromise();
        return res.data;
    }

    /** A new script with no change yet. */
    async create(name: string, label?: string) {
        const res = await this.http.post<IAPIResponse<{ script: string; scriptId: string }>>(this.url('create'), { name, label }).toPromise();
        this.listed = null;
        return res.data;
    }

    /** Takes a change out of a script : the servers which did not make it yet never will. */
    async removeChange(script: string, id: string) {
        const res = await this.http.post<IAPIResponse<{ script: string; changes: number }>>(this.url('remove-change'), { script, id }).toPromise();
        this.listed = null;
        return res.data;
    }

    /** Takes changes as made on this server (made by hand), or not (they run on the next run of the script). */
    async mark(script: string, ids: string[], made: boolean) {
        const res = await this.http.post<IAPIResponse<{ marked: number; made: boolean }>>(this.url('mark'), { script, ids, made }).toPromise();
        return res.data;
    }

    /** Records a change the panel made through a page which does not record by itself (a database made, an index). */
    async record(record: IRecordRequest, change: any): Promise<IRecordAnswer> {
        const res = await this.http.post<IAPIResponse<IRecordAnswer>>(this.url('record'), { record, change }).toPromise();
        return res.data || {};
    }

    /**
     * Tells the person what became of a recording, and makes a new script the one of the next changes. Gives the
     * recording, when there is one.
     */
    told(answer: IRecordAnswer): IRecorded {
        if (!answer) return null;
        if (answer.recorded) {
            const recorded = answer.recorded;
            this.listed = null;
            if (this.choice.mode !== 'script' || this.choice.script !== recorded.script) this.choice = { mode: 'script', script: recorded.script };
            const many = recorded.changes === 1 ? '1 change' : `${recorded.changes} changes`;
            this.ns.showSuccess(recorded.created
                ? `Recorded into the new migration script ${recorded.script}. The next changes go there too.`
                : `Recorded into the migration script ${recorded.script} (${many}).`);
            this.recorded$.next(recorded);
            return recorded;
        }
        if (answer.recordError) this.ns.showWarning(`The change was made, but not recorded : ${answer.recordError}`);
        else if (answer.recordSkipped) this.ns.showInfo(answer.recordSkipped);
        return null;
    }

    // </editor-fold>
}
