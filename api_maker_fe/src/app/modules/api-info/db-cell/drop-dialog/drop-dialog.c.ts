import { ChangeDetectorRef, Component } from '@angular/core';
import { TRecordedOperation } from 'src/app/services/models/migration-recorder.s';
import { IDesignIssue, IGenerated } from '../table-designer/table-designer-model';

/** What the person chose when they remove a table or a database. */
export interface IDropChoice {
    /** What refers to the table goes with it (`CASCADE`). */
    cascade: boolean;
    /** The connections to the database are closed first. */
    force: boolean;
    /** The schemas of API Maker of the tables go too. */
    removeSchemas: boolean;
}

/** What the dialog is opened with. */
export interface IDropDialogOptions {
    what: 'table' | 'collection' | 'database';
    name: string;
    /** Where it is : `instance › database`. */
    where: string;
    /** What goes with it, in words for the person. */
    consequence: string;
    /** How many schemas of API Maker belong to it : the dialog offers to remove them. */
    schemas?: number;
    /** The words of the options the kind of database offers, or none. */
    cascade?: { label: string; hint: string } | null;
    force?: { label: string; hint: string } | null;
    /** The statements which run for a choice : written again when the choice changes. */
    preview: (choice: IDropChoice) => Promise<IGenerated>;
    /** The removal is recorded into a migration script, as the person chose : what it is, and what it is about. */
    record?: { operation: TRecordedOperation; about: string };
}

/**
 * Asks before a table or a database is removed : what runs is shown as it will run, what goes with it is said, and
 * the name is typed to confirm. `show` answers the choice, or nothing when the person cancels.
 */
@Component({
    selector: 'app-w-drop-dialog',
    templateUrl: './drop-dialog.c.html',
    styles: [`
        .dd-script {
            margin: 0; padding: 0.6rem 0.75rem; max-height: 200px; overflow: auto; white-space: pre-wrap;
            font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 0.76rem;
            color: var(--dlg-code-text); background-color: var(--dlg-code-bg); border-radius: 0 0 8px 8px;
        }
        .dd-options { display: flex; flex-direction: column; gap: 0.45rem; margin: 0.75rem 0; }
        .dd-options label { display: flex; align-items: flex-start; gap: 0.5rem; margin: 0; font-size: 0.82rem; color: var(--dlg-text); cursor: pointer; }
        .dd-options small { display: block; color: var(--dlg-text-3); }
        .dd-name { font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-weight: 600; }
        .dd-confirm { margin-top: 0.85rem; }
        .dd-record { display: flex; align-items: center; gap: 0.6rem; margin-top: 0.85rem; }
        .dd-record__cap { font-size: 0.76rem; color: var(--dlg-text-3); white-space: nowrap; }
        .dd-confirm input { font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; }
    `],
})
export class DropDialogC {
    /** Each dialog has an id of its own : the lists of tables and of databases each hold one. */
    private static made = 0;
    readonly modalId = `idDropDialog${++DropDialogC.made}`;
    options: IDropDialogOptions;
    choice: IDropChoice = {
        cascade: false,
        force: false,
        removeSchemas: true,
    };

    generated: IGenerated;
    typed = '';
    loading = false;
    private answer: (choice: IDropChoice | null) => void;
    private asked = 0;

    constructor(private cd: ChangeDetectorRef) {
    }

    /** Opens the dialog : the choice of the person once they confirm, `null` when they cancel. */
    show(options: IDropDialogOptions): Promise<IDropChoice | null> {
        this.answer?.(null);
        this.options = options;
        this.choice = {
            cascade: false,
            force: false,
            removeSchemas: true,
        };
        this.typed = '';
        this.generated = null;
        this.cd.detectChanges();
        $(`#${this.modalId}`).modal('show');
        setTimeout(() => document.getElementById(`${this.modalId}Name`)?.focus(), 350);
        this.write().then();
        return new Promise((resolve) => {
            this.answer = resolve;
        });
    }

    /** The statements of the choice, written again. */
    async write() {
        const asked = ++this.asked;
        this.loading = true;
        try {
            const made = await this.options.preview(this.choice);
            if (asked === this.asked) this.generated = made;
        } catch (_e) {
            if (asked === this.asked) this.generated = null;
        } finally {
            if (asked === this.asked) this.loading = false;
            this.cd.detectChanges();
        }
    }

    get errors(): IDesignIssue[] {
        return (this.generated?.issues || []).filter(issue => issue.level === 'error');
    }

    get warnings(): IDesignIssue[] {
        return (this.generated?.issues || []).filter(issue => issue.level === 'warning');
    }

    /** The name is typed as it is : nothing is removed by a slip of the mouse. */
    get confirmed(): boolean {
        return this.typed.trim() === this.options?.name && !!this.generated?.valid && !this.loading;
    }

    confirm() {
        if (!this.confirmed) return;
        const answer = this.answer;
        this.answer = null;
        $(`#${this.modalId}`).modal('hide');
        answer?.({ ...this.choice });
    }

    cancel() {
        const answer = this.answer;
        this.answer = null;
        $(`#${this.modalId}`).modal('hide');
        answer?.(null);
    }
}
