import { ChangeDetectorRef, Component, EventEmitter, Output } from '@angular/core';
import { MonacoEditorC } from 'common/app/components/monaco-editor/monaco-editor.c';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { SchemaSyncS } from '../table-designer/schema-sync.s';
import { ISchemaSyncAnswer, ISyncDifference, ISyncStatus, syncWords } from '../table-designer/table-designer-model';

/** What the dialog is opened for : a table of a database, and what its schema of API Maker says of it. */
export interface ISchemaSyncContext {
    instanceName: string;
    database: string;
    status: ISyncStatus;
    /** Whether the database is MongoDB : a collection follows its schema only by its validator. */
    mongo: boolean;
}

/**
 * A table and its schema of API Maker which differ : what differs, field by field, and the two ways to settle it.
 * The schema follows the table (its code changed where the table differs, shown before it is saved), or the table
 * follows the schema (the designer opens on the table with the columns the schema asks for).
 */
@Component({
    selector: 'app-w-schema-sync-dialog',
    templateUrl: './schema-sync-dialog.c.html',
    styles: [`
        .ss-table { width: 100%; font-size: 0.8rem; border-collapse: collapse; }
        .ss-table th { padding: 0.35rem 0.5rem; font-size: 0.68rem; font-weight: 700; letter-spacing: 0.4px; text-transform: uppercase; color: var(--dlg-text-3); border-bottom: 1px solid var(--dlg-line-soft); }
        .ss-table td { padding: 0.35rem 0.5rem; border-bottom: 1px solid var(--dlg-line-soft); vertical-align: top; }
        .ss-table tr.is-off td { opacity: 0.5; }
        .ss-field { font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-weight: 600; }
        .ss-what { display: inline-block; padding: 0 0.45rem; border-radius: 999px; font-size: 0.68rem; line-height: 1.2rem; color: var(--dlg-chip-text); background-color: var(--dlg-chip-bg); white-space: nowrap; }
        .ss-ways { display: grid; grid-template-columns: 1fr 1fr; gap: 0.75rem; margin-top: 0.9rem; }
        .ss-way { padding: 0.75rem; border: 1px solid var(--dlg-line); border-radius: 10px; background-color: var(--dlg-surface); display: flex; flex-direction: column; gap: 0.5rem; }
        .ss-way__title { font-weight: 600; }
        .ss-way__text { font-size: 0.78rem; color: var(--dlg-text-2); flex: 1; }
        @media (max-width: 720px) { .ss-ways { grid-template-columns: 1fr; } }
    `],
})
export class SchemaSyncDialogC {
    /** The schema was saved, or removed : the list is read again. */
    @Output() changed = new EventEmitter<void>();
    /** The table follows its schema : the designer opens on it with these columns. */
    @Output() editTable = new EventEmitter<{ table: string; columns: { [field: string]: any }; fields: string[] }>();

    /** Each dialog has an id of its own : the lists of tables and of databases each hold one. */
    private static made = 0;
    readonly modalId = `idSchemaSyncDialog${++SchemaSyncDialogC.made}`;
    readonly syncWords = syncWords;
    ctx: ISchemaSyncContext;
    selected = new Set<string>();
    answer: ISchemaSyncAnswer = null;
    /** The editor of the review : the component, which shows two codes side by side (what it emits shows one). */
    editor: MonacoEditorC = null;
    loading = false;

    constructor(
        private instanceS: InstanceS,
        private schemaSyncS: SchemaSyncS,
        private notificationS: NotificationCS,
        private cd: ChangeDetectorRef,
    ) {
    }

    show(ctx: ISchemaSyncContext) {
        this.ctx = ctx;
        this.answer = null;
        this.selected = new Set(this.fields);
        this.cd.detectChanges();
        $(`#${this.modalId}`).modal('show');
    }

    hide() {
        $(`#${this.modalId}`).modal('hide');
    }

    get differences(): ISyncDifference[] {
        return this.ctx?.status?.differences || [];
    }

    /** The fields which differ, each once. */
    get fields(): string[] {
        return [...new Set(this.differences.map(difference => difference.field))];
    }

    toggle(field: string) {
        if (this.selected.has(field)) this.selected.delete(field);
        else this.selected.add(field);
    }

    toggleAll() {
        this.selected = this.selected.size === this.fields.length ? new Set() : new Set(this.fields);
    }

    /** Whether the table can follow the schema for the fields chosen : the schema asks for a column of one of them.
     * A column the schema does not know is not removed by it : that is the person's to do in the designer. */
    get tableCanFollow(): boolean {
        const columns = this.ctx?.status?.columns || {};
        return [...this.selected].some(field => !!columns[field]);
    }

    shown(value: any): string {
        if (value === null || value === undefined) return '—';
        if (value === true) return 'yes';
        if (value === false) return 'no';
        return String(value);
    }

    /** The code of the schema changed for the fields chosen, shown beside the code there is. */
    async schemaFollows() {
        this.loading = true;
        this.cd.detectChanges();
        try {
            const res = await this.instanceS.syncSchema(this.ctx.instanceName, {
                database: this.ctx.database,
                table: this.ctx.status.table,
                only: [...this.selected],
            });
            this.editor = null;
            this.answer = res.data;
            // The editor comes with the answer : it shows the two codes once its page is ready (editorReady).
            this.cd.detectChanges();
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The schema could not be changed : change it by hand.');
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }

    /** The editor of the review is ready : the schema as it is on the left, as it will be on the right, where the
     * person may change it. */
    editorReady(editor: MonacoEditorC) {
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, those of the code of a schema.
        this.editor = editor;
        if (this.answer) editor.initDiffEditor(this.answer.before || '', this.answer.after, 'typescript', false, false);
    }

    async saveSchema() {
        if (!this.answer) return;
        const edited = this.editor?.editorDiff?.getModel?.()?.modified?.getValue?.();
        const code = typeof edited === 'string' && edited.trim() ? edited : this.answer.after;
        this.loading = true;
        this.cd.detectChanges();
        try {
            await this.schemaSyncS.save(this.ctx.instanceName, this.ctx.database, this.answer, code);
            this.notificationS.showSuccess(`The schema of ${this.ctx.status.table} follows its table.`);
            this.changed.emit();
            this.hide();
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The schema could not be saved : its code is in the editor, change it and try again.');
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }

    /** The designer opens on the table with the columns the schema asks for, for the fields chosen. */
    tableFollows() {
        const fields = [...this.selected];
        this.hide();
        this.editTable.emit({
            table: this.ctx.status.table,
            columns: this.ctx.status.columns || {},
            fields,
        });
    }

    /** A schema whose table is gone is removed, with what belongs to it. */
    async removeSchema() {
        this.loading = true;
        try {
            await this.schemaSyncS.remove([this.ctx.status.schemaId]);
            this.notificationS.showSuccess(`The schema of ${this.ctx.status.table} is removed.`);
            this.changed.emit();
            this.hide();
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The schema could not be removed.');
        } finally {
            this.loading = false;
            this.cd.detectChanges();
        }
    }
}
