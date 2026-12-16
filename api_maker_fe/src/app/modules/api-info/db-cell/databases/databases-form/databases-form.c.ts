import { Component, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { FormBuilder, FormGroup, Validators } from '@angular/forms';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { InstanceS } from 'src/app/services/models/instance.s';
import { MigrationRecorderS } from 'src/app/services/models/migration-recorder.s';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { EFormAction } from 'common/app/enums/EFormAction';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from 'common/app/services/general-c.s';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { IAltered, IChange, IDesignerMeta, IDesignIssue, IGenerated } from '../../table-designer/table-designer-model';

/** What a new database is told besides its name : the fields its kind takes (`meta.databaseOptions`). */
interface IDatabaseOptions {
    ifNotExists?: boolean;
    charset?: string;
    collation?: string;
    owner?: string;
    template?: string;
    encoding?: string;
    locale?: string;
    firstCollection?: string;
}

@Component({
    selector: 'app-w-databases-form',
    templateUrl: './databases-form.c.html',
    styles: [`
        .db-options { margin-top: 0.4rem; }
        .db-flags { display: flex; flex-direction: column; gap: 0.35rem; }
        .db-flags label { display: inline-flex; align-items: center; gap: 0.45rem; margin: 0; font-size: 0.8rem; color: var(--dlg-text-2); cursor: pointer; }
        .db-preview { margin-top: 0.9rem; }
        .db-preview__code {
            margin: 0; padding: 0.6rem 0.75rem; max-height: 180px; overflow: auto; white-space: pre-wrap;
            font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 0.76rem;
            color: var(--dlg-code-text); background-color: var(--dlg-code-bg); border-radius: 0 0 8px 8px;
        }
    `],
})
export class DatabasesFormC implements OnInit, OnDestroy {
    @Input() data: IFormDataInstance<IDatabase>;

    loading = {
        form: false,
        preview: false,
    };

    meta: IDesignerMeta;
    options: IDatabaseOptions = {};
    preview: IGenerated & { changes?: IChange[] };
    /** The database being edited, as the server read it, and its tables. */
    original: any = null;
    tables: string[] = [];
    notes: string[] = [];
    /** The schemas of API Maker of the tables follow a database renamed. */
    schemasFollow = true;
    /** The databases of PostgreSQL a new one is a copy of. */
    readonly templates = ['template1', 'template0'];
    private previewTimer: any;
    private asked = 0;
    EFormMode = EFormMode;
    form: FormGroup;
    subscriptions: ISubscription[] = [];

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        private authCS: AuthCS<IUser>,
        private eventCenter: EventCenterS,
        public recorderS: MigrationRecorderS,
    ) {
    }

    ngOnInit(): void {
        this.createForm();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (!data) return;
            this.form.enable();
            if (data.action === EFormAction.OPEN_FORM_IN_EDIT_MODE) {
                this.form.reset();
                this.form.patchValue({ name: this.data.formData.db });
                await this.prepareEdit();
            } else if (data.action === EFormAction.OPEN_FORM_IN_VIEW_MODE) {
                this.form.reset();
                this.form.patchValue({ name: this.data.formData.db });
                this.form.disable();
            } else if (data.action === EFormAction.OPEN_FORM_IN_ADD_MODE) {
                this.form.reset();
                await this.prepareOptions();
            }
        }));
        this.subscriptions.push(this.form.get('name').valueChanges.subscribe(() => this.previewSoon()));
    }

    /** The options the kind of the instance takes, with what a new database of it is usually given. */
    private async prepareOptions() {
        this.preview = null;
        const instance = this.eventCenter.instance.selectedInstances.value?.[0];
        if (!instance) return;
        try {
            const res = await this.instanceS.getTableDesignerMeta(instance.name);
            this.meta = res.data;
        } catch (_e) {
            this.meta = null;
            return;
        }
        const kind = this.meta.kind;
        this.options = {};
        if (this.has('ifNotExists')) this.options.ifNotExists = true;
        if (kind === 'MYSQL_DB' || kind === 'MARIA_DB') this.options.charset = 'utf8mb4';
        if (kind === 'POSTGRE_SQL_DB') this.options.encoding = 'UTF8';
        this.previewSoon();
    }

    /** The database chosen, read from the server : its options fill the form, and what changes is written as it
     * is typed. */
    private async prepareEdit() {
        this.preview = null;
        this.original = null;
        this.notes = [];
        this.tables = [];
        this.schemasFollow = true;
        const instance = this.eventCenter.instance.selectedInstances.value?.[0];
        if (!instance) return;
        this.loading.form = true;
        try {
            this.meta = (await this.instanceS.getTableDesignerMeta(instance.name)).data;
            const res = await this.instanceS.describeDatabase(instance.name, {
                database: this.data.formData.db,
            });
            this.original = res.data.design;
            this.tables = res.data.tables || [];
            this.notes = res.data.notes || [];
            this.options = {};
            for (const key of ['charset', 'collation', 'owner']) if (this.original[key]) (this.options as any)[key] = this.original[key];
            this.form.patchValue({ name: this.original.name });
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, `Unable to read ${this.data.formData.db}.`);
            this.meta = null;
        } finally {
            this.loading.form = false;
        }
        this.previewSoon();
    }

    get isEdit(): boolean {
        return this.data?.mode === EFormMode.EDIT;
    }

    /** What the kind of database changes on a database there is. */
    private readonly editable: { [kind: string]: string[] } = {
        MYSQL_DB: ['charset', 'collation'],
        MARIA_DB: ['charset', 'collation'],
        POSTGRE_SQL_DB: ['owner'],
        MONGO_DB: [],
    };

    /** Whether the kind of the instance takes this option : for a new database, or for one there is. */
    has(option: string): boolean {
        if (this.isEdit) return !!this.meta && (this.editable[this.meta.kind] || []).includes(option);
        return !!this.meta?.databaseOptions?.includes(option);
    }

    get renamed(): boolean {
        return this.isEdit && !!this.original && (this.form.get('name').value || '').trim() !== this.original.name;
    }

    get changes(): IChange[] {
        return this.preview?.changes || [];
    }

    /** The design of the database, as the server is sent it. */
    private design(): any {
        const design: any = { name: (this.form.get('name').value || '').trim() };
        for (const [key, value] of Object.entries(this.options)) {
            if (value === '' || value === null || value === undefined) continue;
            if (this.has(key)) design[key] = value;
        }
        return design;
    }

    /** The statements of the database are written again a moment after a change. */
    previewSoon() {
        clearTimeout(this.previewTimer);
        if (!this.meta || (this.data?.mode !== EFormMode.ADD && !(this.isEdit && this.original))) return;
        this.previewTimer = setTimeout(() => this.writePreview().then(), 250);
    }

    private async writePreview() {
        const instance = this.eventCenter.instance.selectedInstances.value?.[0];
        if (!instance || !this.form.get('name').value) {
            this.preview = null;
            return;
        }
        const asked = ++this.asked;
        this.loading.preview = true;
        try {
            const res = this.isEdit
                ? await this.instanceS.alterDatabase(instance.name, {
                    database: this.original.name,
                    original: this.original,
                    design: this.design(),
                })
                : await this.instanceS.generateDatabaseScript(instance.name, this.design());
            if (asked === this.asked) this.preview = res.data;
        } catch (_e) {
            if (asked === this.asked) this.preview = null;
        } finally {
            if (asked === this.asked) this.loading.preview = false;
        }
    }

    /** The first issue the server found with a field, or only one of a level. */
    issueOf(path: string, level?: 'error' | 'warning'): IDesignIssue {
        return this.preview?.issues?.find(issue => issue.path === path && (!level || issue.level === level));
    }

    get previewErrors(): IDesignIssue[] {
        return (this.preview?.issues || []).filter(issue => issue.level === 'error' && issue.path !== 'name');
    }

    /** The first error of the statements written for the database (a name the server refuses) : the footer says it, as
     * Save waits for it. */
    get previewProblem(): string {
        if (!this.preview || this.preview.valid) return '';
        return (this.preview.issues || []).find(issue => issue.level === 'error')?.message || '';
    }

    get previewWarnings(): IDesignIssue[] {
        return (this.preview?.issues || []).filter(issue => issue.level === 'warning');
    }

    get canSave(): boolean {
        if (this.isEdit) return this.form.valid && !!this.preview?.valid && this.changes.length > 0 && !this.loading.preview;
        return this.form.valid && !(this.preview && !this.preview.valid);
    }

    createForm() {
        this.form = this.fb.group({
            name: <any>[null, [Validators.required]],
        });
    }

    /** The instance the database belongs to : the one selected on the page. */
    get instanceName(): string {
        return this.eventCenter.instance.selectedInstances.value?.[0]?.name;
    }

    showModal() {
        $('#idDatabasesForm').modal('show');
    }

    hideModal() {
        $('#idDatabasesForm').modal('hide');
    }

    async save() {
        const formData: { name: string; } = this.form.getRawValue();
        try {
            this.loading.form = true;

            const instance = this.eventCenter.instance.selectedInstances.value[0];
            if (this.isEdit) {
                const design = this.design();
                const summary = this.renamed ? `Rename database ${this.original.name} to ${design.name}` : `Change database ${this.original.name}`;
                const record = this.recorderS.bodyOf(this.recorderS.choice, 'ALTER_DATABASE', { name: design.name, summary });
                const res = await this.instanceS.alterDatabase(instance.name, {
                    database: this.original.name,
                    original: this.original,
                    design,
                    run: true,
                    schemas: this.schemasFollow ? 'move' : 'keep',
                    ...(record ? { record } : {}),
                });
                const failed = res.data.report?.statements?.find(statement => statement.status === 'failed');
                if (failed) {
                    this.loading.form = false;
                    this.ns.showError(failed.error?.message || 'Unable to change the database.');
                    return;
                }
                this.recorderS.told(res.data);
                const moved = res.data.schemasMoved ? `, ${res.data.schemasMoved} schema${res.data.schemasMoved === 1 ? '' : 's'} moved with it` : '';
                this.ns.showSuccess(`Database ${this.original.name} ${this.renamed ? 'renamed' : 'changed'}${moved}.`);
                this.eventCenter.schemaSaved.next(true);
                this.data.eventChannel.emit({ action: EFormAction.UPDATED });
                this.loading.form = false;
                return;
            }
            if (this.data.mode === EFormMode.ADD) {
                const body = {
                    ...this.design(),
                };
                await this.instanceS.createDatabase<any>(instance, body).toPromise();
                await this.recordCreated(instance.name, this.design());
            }

            this.ns.showSuccess(`Database ${this.data.mode === EFormMode.ADD ? 'created' : 'renamed'} successfully.`);
            this.data.eventChannel.emit({
                action: this.data.mode === EFormMode.ADD ? EFormAction.SAVED : EFormAction.UPDATED,
            });
            this.loading.form = false;
        } catch (e) {
            this.loading.form = false;
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save database.');
        }
    }

    /** The database made is recorded into the migration script the person chose : every server makes it too. */
    private async recordCreated(instanceName: string, design: any) {
        const record = this.recorderS.bodyOf(this.recorderS.choice, 'CREATE_DATABASE', { name: design.name, summary: `Create database ${design.name}` });
        if (!record) return;
        const change: any = { operation: 'CREATE_DATABASE', instance: instanceName, database: design.name, design };
        try {
            this.recorderS.told(await this.recorderS.record(record, change));
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'The database was made, but could not be recorded into the migration script.');
        }
    }

    ngOnDestroy(): void {
        clearTimeout(this.previewTimer);
        this.generalS.unsubscribe(this.subscriptions);
    }
}
