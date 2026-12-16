import { ChangeDetectorRef, Component, EventEmitter, NgZone, OnDestroy, Output } from '@angular/core';
import { MonacoEditorC } from 'common/app/components/monaco-editor/monaco-editor.c';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { InstanceS } from 'src/app/services/models/instance.s';
import { IRecordRequest, MigrationRecorderS, TRecordedOperation } from 'src/app/services/models/migration-recorder.s';
import { SchemaSyncS, TSchemaSyncChoice } from './schema-sync.s';
import {
    applyType,
    cellText,
    columnState,
    COLUMN_PRESETS,
    destructiveStatements,
    draftKey,
    duplicateColumn,
    errorDetails,
    errorLine,
    findType,
    formatMillis,
    fromServer,
    IChange,
    IColumnDesign,
    IDataTypeMeta,
    IDesignerMeta,
    IDesignIssue,
    IForeignKeyDesign,
    IGenerated,
    IIndexDesign,
    IScriptProblem,
    IScriptReport,
    IScriptStatementView,
    ISchemaSyncAnswer,
    isChanged,
    issuePlace,
    issuesByPath,
    issuesUnder,
    isWorthKeeping,
    ITableDesign,
    moveItem,
    newCheck,
    newColumn,
    newDesign,
    newForeignKey,
    newIndex,
    parseDraft,
    presetColumns,
    recordedSummary,
    removeColumn,
    removedColumns,
    renameColumn,
    renamesOf,
    reportSentence,
    restoreColumn,
    rowColumns,
    serializeDraft,
    setAutoIncrement,
    setPrimaryKey,
    statementSummary,
    suggestedIndexName,
    toPayload,
    typeLabel,
    withAskedColumns,
} from './table-designer-model';

/** What the designer is opened for : a database of an instance, and a table of it to edit. */
export interface ITableDesignerContext {
    instanceName: string;
    database: string;
    /** The tables of the database, for the foreign keys. */
    tables: string[];
    /** The table to edit, as the list of tables names it (`schema.table` where tables are in schemas). */
    table?: string;
    /** The columns a schema of API Maker asks for (`sync-status`), put into the table when it opens, the ones of
     * `fields` only when it names some. */
    asked?: { columns: { [field: string]: any }; fields?: string[] };
}

/** An option of a `p-dropdown` of the designer. */
interface IChoice<T = string> {
    label: string;
    value: T;
    disabled?: boolean;
}

const DEFAULT_KINDS: IChoice[] = [
    { label: '—', value: 'none' },
    { label: 'Value', value: 'value' },
    { label: 'Expression', value: 'expression' },
    { label: 'NULL', value: 'null' },
];

/** The tabs of the designer : the table and its columns, its script, then what else a table has. */
export type TDesignTab = 'design' | 'sql' | 'indexes' | 'foreignKeys' | 'checks' | 'options';

/** Keys of the editor (Monaco) : Ctrl / ⌘ + Enter. */
const KEY = {
    ctrlCmd: 2048,
    enter: 3,
};

/**
 * The designer of tables : a table (or a collection of MongoDB) designed column by column with what its database
 * offers, its script written by the server as it is designed, and an editor of scripts which runs any number of
 * statements and says what became of each.
 */
@Component({
    selector: 'app-w-table-designer',
    templateUrl: './table-designer.c.html',
    styleUrls: ['./table-designer.c.scss'],
})
export class TableDesignerC implements OnDestroy {
    /** A table was made, or a script ran : the list of tables is read again. */
    @Output() changed = new EventEmitter<void>();

    readonly modalId = 'idTableDesigner';
    readonly presets = COLUMN_PRESETS;
    readonly formatMillis = formatMillis;
    readonly statementSummary = statementSummary;
    readonly cellText = cellText;
    readonly rowColumns = rowColumns;
    readonly errorDetails = errorDetails;

    // The options of the dropdowns which do not depend on the database
    readonly defaultKinds = DEFAULT_KINDS;
    /** A column which is never NULL has no NULL default. */
    readonly defaultKindsNotNull = DEFAULT_KINDS.map(kind => ({ ...kind, disabled: kind.value === 'null' }));
    readonly validationLevels: IChoice[] = [
        { label: 'strict (default)', value: '' },
        { label: 'moderate : documents there already are not checked', value: 'moderate' },
        { label: 'off', value: 'off' },
    ];
    readonly validationActions: IChoice[] = [
        { label: 'is refused (error)', value: '' },
        { label: 'is written, and logged (warn)', value: 'warn' },
        { label: 'is refused, and logged (8.1+)', value: 'errorAndLog' },
    ];
    readonly granularities: IChoice[] = [
        { label: 'seconds (default)', value: '' },
        { label: 'minutes', value: 'minutes' },
        { label: 'hours', value: 'hours' },
    ];
    readonly strengths: IChoice<number>[] = [
        { label: '3 (default)', value: null },
        { label: '1 : letters only, no case, no accents', value: 1 },
        { label: '2 : accents count, case does not', value: 2 },
        { label: '4', value: 4 },
        { label: '5 : identical', value: 5 },
    ];
    /** The options which depend on the database, made again when its meta changes. */
    private choicesOf: { meta: IDesignerMeta; indexMethods: IChoice[]; itemTypes: IChoice[] } = null;

    ctx: ITableDesignerContext;
    meta: IDesignerMeta;
    private metas = new Map<string, IDesignerMeta>();

    tab: 'design' | 'script' = 'design';
    /** A new table, or one there is. */
    mode: 'create' | 'edit' = 'create';
    loading = {
        meta: false,
        generate: false,
        run: false,
        create: false,
        describe: false,
        sync: false,
    };

    // ── A table there is ──
    /** The design the table was read with : what the statements change it from. */
    original: ITableDesign = null;
    /** What of the table the designer does not show, as the server said it. */
    notes: string[] = [];
    /** The changes the design makes, as the server wrote them. */
    changes: IChange[] = [];
    /** The uids of the columns a schema asked for, shown apart until the table is changed. */
    askedColumns = new Set<string>();

    // ── The schema of API Maker, after the table changed ──
    /** The code of the schema changed to follow the table, while the person looks at it. */
    syncAnswer: ISchemaSyncAnswer = null;
    /** The editor of that code : the component, which shows two codes side by side (what it emits shows one). */
    syncEditor: MonacoEditorC = null;
    syncChoice: TSchemaSyncChoice = 'ask';
    rememberSync = false;

    // ── Design ──
    design: ITableDesign;
    generated: IGenerated;
    issues: IDesignIssue[] = [];
    byPath: { [path: string]: IDesignIssue[] } = {};
    expanded = new Set<string>();
    typeOptions: any[] = [];
    previewEditor: any;
    restorable: { savedAt: number; design?: ITableDesign; script?: string } = null;
    newValue: { [uid: string]: string } = {};
    /** The path of a field of MongoDB typed for an index, by the uid of the index. */
    newPath: { [uid: string]: string } = {};
    /** The columns of the tables foreign keys refer to. */
    refColumns: { [table: string]: string[] } = {};
    /** The tab of the designer which is open, and the tabs the database has (no foreign keys in MongoDB…). */
    designTab: TDesignTab = 'design';
    designTabs: TDesignTab[] = ['design', 'sql', 'indexes', 'options'];
    /** The errors of the design, by the tab which shows their field. */
    tabErrors: { [tab in TDesignTab]?: number } = {};
    /** The name was left once : its error shows under it from then on, not while the dialog opens. */
    nameTouched = false;

    private generateTimer: any;
    private generation = 0;
    private draftTimer: any;

    // ── Script ──
    script = '';
    scriptEditor: any;
    statements: IScriptStatementView[] = [];
    problem: IScriptProblem = null;
    report: IScriptReport = null;
    stopOnError = true;
    atomic = false;
    openResult: number = null;
    private decorations: string[] = [];
    private splitTimer: any;

    constructor(
        private instanceS: InstanceS,
        private notificationS: NotificationCS,
        private generalS: GeneralCS,
        private confirmationService: ConfirmationService,
        private cd: ChangeDetectorRef,
        private zone: NgZone,
        private schemaSyncS: SchemaSyncS,
        public recorderS: MigrationRecorderS,
    ) {
    }

    // <editor-fold desc="The migration recorder">

    /** What the designer makes now, as the migration recorder records it. */
    get recordOperation(): TRecordedOperation {
        if (this.tab === 'script') return 'RUN_SCRIPT';
        return this.isEdit ? 'ALTER_TABLE' : 'CREATE_TABLE';
    }

    /** The table the change is about, for the name of a new migration script. */
    get recordAbout(): string {
        return this.tab === 'script' ? '' : (this.design?.name || this.ctx?.table || '');
    }

    /** Where what runs now is recorded (`record` of the body), or nothing when changes are not recorded. */
    private recordOf(operation: TRecordedOperation, table?: string, summary?: string): IRecordRequest {
        const recorder = this.recorderS;
        if (!recorder) return undefined;
        return recorder.bodyOf(recorder.choice, operation, { table, summary });
    }

    // </editor-fold>

    // <editor-fold desc="Opening">

    get isMongo(): boolean {
        return this.meta?.kind === 'MONGO_DB';
    }

    get what(): string {
        return this.isMongo ? 'collection' : 'table';
    }

    get features() {
        return this.meta?.features;
    }

    get isEdit(): boolean {
        return this.mode === 'edit';
    }

    /** Opens the designer on a database : `tab` says where it starts. With a table (`ctx.table`) the designer edits
     * that table : it is read from the server, every field filled. */
    async showModal(ctx: ITableDesignerContext, tab: 'design' | 'script' = 'design') {
        this.ctx = ctx;
        this.tab = tab;
        this.mode = ctx.table ? 'edit' : 'create';
        this.report = null;
        this.problem = null;
        this.statements = [];
        this.openResult = null;
        this.expanded.clear();
        this.refColumns = {};
        this.original = null;
        this.notes = [];
        this.changes = [];
        this.askedColumns.clear();
        this.syncAnswer = null;
        this.design = null;
        $(`#${this.modalId}`).modal('show');
        this.loading.meta = true;
        try {
            this.meta = await this.metaOf(ctx.instanceName);
        } catch (e) {
            this.loading.meta = false;
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.hideModal();
            return;
        }
        this.loading.meta = false;
        this.typeOptions = this.groupedTypes(this.meta);
        this.designTabs = this.tabsOf(this.meta);
        this.designTab = 'design';
        this.tabErrors = {};
        this.nameTouched = false;
        this.script = '';
        this.atomic = false;
        this.generated = null;
        this.issues = [];
        this.byPath = {};
        if (this.isEdit) {
            if (!await this.readTable()) {
                this.hideModal();
                return;
            }
            this.restorable = null;
            if (ctx.asked) {
                const taken = withAskedColumns(this.meta, this.design, ctx.asked.columns, ctx.asked.fields);
                for (const column of taken) this.askedColumns.add(column.uid);
            }
        } else {
            this.design = newDesign(this.meta);
            this.restorable = this.readDraft();
        }
        this.cd.detectChanges();
        this.scriptEditor?.setValue(this.script);
        this.scriptEditor?.setLanguage?.(this.meta.language);
        this.previewEditor?.setLanguage?.(this.meta.language);
        this.designChanged(true);
        setTimeout(() => document.getElementById('idTableDesignerName')?.focus(), 350);
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    /** Closes the designer, after a question when a table there is was changed and the change did not run. */
    close() {
        if (!this.isEdit || !this.original || !this.design || this.syncAnswer || !isChanged(this.meta, this.original, this.design)) {
            this.hideModal();
            return;
        }
        this.confirmationService.confirm({
            header: 'Leave the changes ?',
            icon: 'pi pi-exclamation-triangle',
            message: `The changes to ${this.escape(this.original.name)} have not been applied : they are lost when the designer closes.`,
            acceptLabel: 'Close',
            rejectLabel: 'Keep editing',
            accept: () => this.hideModal(),
        });
    }

    /** The table of the context, read from the server : the design it was, and the one the person edits. */
    private async readTable(): Promise<boolean> {
        this.loading.describe = true;
        this.cd.detectChanges();
        try {
            const res = await this.instanceS.describeTable(this.ctx.instanceName, {
                database: this.ctx.database,
                table: this.ctx.table,
            });
            this.original = fromServer(res.data.design);
            this.design = JSON.parse(JSON.stringify(this.original));
            this.notes = res.data.notes || [];
            return true;
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, `Unable to read ${this.ctx.table}.`);
            return false;
        } finally {
            this.loading.describe = false;
            this.cd.detectChanges();
        }
    }

    /** The name the list of tables gives the table of the design : `schema.table` where tables are in schemas. */
    private listedName(design: ITableDesign): string {
        if (!this.meta?.defaultSchema) return design.name;
        return `${(design.schema || this.meta.defaultSchema).trim()}.${design.name.trim()}`;
    }

    /** Whether the design differs from the table it was read from. */
    get hasChanges(): boolean {
        return this.isEdit && !!this.original && !!this.design && isChanged(this.meta, this.original, this.design);
    }

    /** What became of a column of a table there is : `new`, `changed`, `renamed`, or nothing. */
    stateOf(column: IColumnDesign): 'new' | 'changed' | 'renamed' | null {
        return this.isEdit && this.original ? columnState(this.meta, this.original, column) : null;
    }

    /** The name a column had, for one renamed. */
    wasNamed(column: IColumnDesign): string {
        return column.originalName && column.originalName !== column.name ? column.originalName : '';
    }

    /** The columns of the table the design removes. */
    get removed(): IColumnDesign[] {
        return this.isEdit && this.original && this.design ? removedColumns(this.original, this.design) : [];
    }

    /** A column removed put back as it was. */
    restore(column: IColumnDesign) {
        restoreColumn(this.original, this.design, column.name);
        this.designChanged();
    }

    /** The design back to the table as it is. */
    resetDesign() {
        if (!this.original) return;
        this.design = JSON.parse(JSON.stringify(this.original));
        this.askedColumns.clear();
        this.expanded.clear();
        this.designChanged(true);
    }

    get riskyChanges(): IChange[] {
        return this.changes.filter(change => change.risky);
    }

    /** The icon of a change. */
    changeIcon(change: IChange): string {
        switch (change.action) {
        case 'add': return 'fas fa-plus-circle';
        case 'drop': return 'fas fa-minus-circle';
        case 'rename': return 'fas fa-i-cursor';
        default: return 'fas fa-pen';
        }
    }

    /** What a change is about, in a word. */
    changeWhat(change: IChange): string {
        const words: { [what: string]: string } = {
            table: this.isMongo ? 'Collection' : 'Table',
            column: this.isMongo ? 'Field' : 'Column',
            primaryKey: 'Primary key',
            index: 'Index',
            foreignKey: 'Foreign key',
            check: 'Check',
            option: 'Option',
            database: 'Database',
        };
        return words[change.what] || change.what;
    }

    /** Shows the place of the design a change is about. */
    goToChange(change: IChange) {
        if (!change.path) return;
        this.goTo({
            level: 'warning',
            path: change.path,
            message: '',
        });
    }

    private async metaOf(instanceName: string): Promise<IDesignerMeta> {
        const known = this.metas.get(instanceName);
        if (known) return known;
        const res = await this.instanceS.getTableDesignerMeta(instanceName);
        this.metas.set(instanceName, res.data);
        return res.data;
    }

    /** The types of the kind, grouped as the list shows them. */
    private groupedTypes(meta: IDesignerMeta): any[] {
        const groups = meta.groups
            .map(group => ({
                label: group.label,
                items: meta.types
                    .filter(type => type.group === group.name)
                    .map(type => ({
                        label: type.name,
                        value: type.name,
                        type,
                    })),
            }))
            .filter(group => group.items.length);
        if (meta.sql) {
            groups.push({
                label: 'Other',
                items: [{
                    label: 'Custom type…',
                    value: '__custom__',
                    type: null,
                }],
            });
        }
        return groups;
    }

    /** The tabs of the designer for a kind of database, in the order the tab strip shows them. */
    private tabsOf(meta: IDesignerMeta): TDesignTab[] {
        const tabs: TDesignTab[] = ['design', 'sql', 'indexes'];
        if (meta.features?.foreignKeys) tabs.push('foreignKeys');
        if (meta.features?.checks) tabs.push('checks');
        tabs.push('options');
        return tabs;
    }

    get designTabIndex(): number {
        return Math.max(0, this.designTabs.indexOf(this.designTab));
    }

    designTabChosen(index: number) {
        this.designTab = this.designTabs[index] || 'design';
    }

    /** The tab which shows the field of a path of the design. */
    private tabOf(path: string): TDesignTab {
        if (/^indexes/.test(path)) return 'indexes';
        if (/^foreignKeys/.test(path) && this.designTabs.includes('foreignKeys')) return 'foreignKeys';
        if (/^checks/.test(path) && this.designTabs.includes('checks')) return 'checks';
        if (/^options/.test(path) || path === 'primaryKeyName') return 'options';
        return 'design';
    }

    // </editor-fold>

    // <editor-fold desc="Drafts">

    private get draftStorageKey(): string {
        return this.ctx ? draftKey(this.ctx.instanceName, this.ctx.database) : '';
    }

    private readDraft() {
        try {
            return parseDraft(localStorage.getItem(this.draftStorageKey), Date.now());
        } catch (_e) {
            return null;
        }
    }

    private saveDraftSoon() {
        clearTimeout(this.draftTimer);
        // A table there is is read from the server again : nothing of it is kept in the browser.
        if (this.isEdit) return;
        this.draftTimer = setTimeout(() => {
            try {
                const design = this.design && this.meta && isWorthKeeping(this.meta, this.design) ? this.design : undefined;
                const script = this.script && this.script !== this.meta?.example ? this.script : undefined;
                if (!design && !script) localStorage.removeItem(this.draftStorageKey);
                else localStorage.setItem(this.draftStorageKey, serializeDraft(design, script, Date.now()));
            } catch (_e) {
                // A browser which keeps nothing keeps no draft.
            }
        }, 600);
    }

    restoreDraft() {
        const draft = this.restorable;
        this.restorable = null;
        if (!draft) return;
        if (draft.design) this.design = draft.design;
        if (draft.script) {
            this.script = draft.script;
            this.scriptEditor?.setValue(this.script);
        }
        this.designChanged(true);
    }

    forgetDraft() {
        this.restorable = null;
        try {
            localStorage.removeItem(this.draftStorageKey);
        } catch (_e) {
            // Nothing to forget.
        }
    }

    // </editor-fold>

    // <editor-fold desc="Design : the script as it is designed">

    /** The design changed : its script is asked for again a moment later, and the draft is kept. */
    designChanged(now = false) {
        clearTimeout(this.generateTimer);
        this.saveDraftSoon();
        if (now) this.generate().then();
        else this.generateTimer = setTimeout(() => this.generate().then(), 280);
    }

    /** The script of the design, from the server. Answers which come after a newer question are dropped. */
    async generate(): Promise<IGenerated> {
        if (!this.meta || !this.design) return null;
        const asked = ++this.generation;
        this.loading.generate = true;
        try {
            const res = this.isEdit && this.original
                ? await this.instanceS.alterTable(this.ctx.instanceName, {
                    database: this.ctx.database,
                    original: toPayload(this.meta, this.original),
                    design: toPayload(this.meta, this.design),
                })
                : await this.instanceS.generateTableScript(this.ctx.instanceName, toPayload(this.meta, this.design));
            if (asked !== this.generation) return null;
            this.generated = res.data;
            this.changes = (res.data as any).changes || [];
            this.issues = res.data.issues || [];
            this.byPath = issuesByPath(this.issues);
            this.tabErrors = {};
            for (const found of this.errors) {
                const tab = this.tabOf(found.path);
                this.tabErrors[tab] = (this.tabErrors[tab] || 0) + 1;
            }
            this.previewEditor?.setValue(this.generated.valid && this.generated.script ? this.generated.script : this.placeholderScript());
            return this.generated;
        } catch (e) {
            if (asked === this.generation) this.notificationS.showErrorMessageFromErrorObject(e);
            return null;
        } finally {
            if (asked === this.generation) this.loading.generate = false;
            this.cd.detectChanges();
        }
    }

    private placeholderScript(): string {
        const comment = this.isMongo ? '//' : '--';
        if (this.isEdit && !this.errors.length) return `${comment} Nothing to change : the design is the table as it is.\n`;
        const lines = this.issues.filter(issue => issue.level === 'error').map(issue => `${comment} ✗ ${issuePlace(this.design, issue.path)} : ${issue.message}`);
        return `${comment} The script is written once the design holds no error :\n${lines.join('\n')}\n`;
    }

    get errors(): IDesignIssue[] {
        return this.issues.filter(issue => issue.level === 'error');
    }

    get warnings(): IDesignIssue[] {
        return this.issues.filter(issue => issue.level === 'warning');
    }

    /** The first issue of a place, for the field there. */
    issue(path: string): IDesignIssue {
        return this.byPath[path]?.[0];
    }

    bad(path: string): boolean {
        return !!this.byPath[path]?.some(issue => issue.level === 'error');
    }

    rowIssues(index: number): IDesignIssue[] {
        return issuesUnder(this.issues, `columns[${index}]`);
    }

    place(issue: IDesignIssue): string {
        const fields: { [path: string]: string } = {
            name: `${this.isMongo ? 'Collection' : 'Table'} name`,
            schema: 'Schema',
            primaryKeyName: 'Options › Name of the primary key',
        };
        return fields[issue.path] || issuePlace(this.design, issue.path);
    }

    /** Shows the field of an issue : its tab is opened, its column too, and the field gets the focus. */
    goTo(issue: IDesignIssue) {
        const column = /^columns\[(\d+)\]\.?(.*)$/.exec(issue.path);
        if (column) {
            const target = this.design.columns[Number(column[1])];
            const inRow = ['name', 'type', 'length', 'precision', 'scale', 'default', 'default.value', 'default.kind', 'primaryKey', 'nullable'];
            if (target && !inRow.includes(column[2])) this.expanded.add(target.uid);
        }
        this.tab = 'design';
        this.designTab = this.tabOf(issue.path);
        if (issue.path === 'name') this.nameTouched = true;
        this.cd.detectChanges();
        setTimeout(() => {
            const field = document.querySelector(`[data-path="${issue.path}"]`) as HTMLElement
                || document.querySelector(`[data-path^="${issue.path.replace(/\..*$/, '')}"]`) as HTMLElement;
            field?.scrollIntoView({
                block: 'center',
                behavior: 'smooth',
            });
            // a dropdown or a suggest input : its input takes the focus
            const input = field?.matches('input, select, textarea, button') ? field
                : field?.querySelector('input:not([type="hidden"]), select, textarea') as HTMLElement;
            (input || field)?.focus?.();
            field?.classList.add('td-flash');
            setTimeout(() => field?.classList.remove('td-flash'), 1200);
        }, 50);
    }

    // </editor-fold>

    // <editor-fold desc="Design : columns">

    typeOf(column: IColumnDesign): IDataTypeMeta {
        return findType(this.meta, column.type);
    }

    label(column: IColumnDesign): string {
        return typeLabel(this.meta, column);
    }

    isCustomType(column: IColumnDesign): boolean {
        return !!column.type && !this.typeOf(column);
    }

    trackByUid(_: number, item: { uid: string }) {
        return item.uid;
    }

    trackByIndex(index: number) {
        return index;
    }

    /** The issues of an item of a list (`foreignKeys[1]`) the fields of the item do not show. */
    issuesOfItem(list: string, index: number): IDesignIssue[] {
        const shown = ['refTable', 'name', 'onDelete'];
        return issuesUnder(this.issues, `${list}[${index}]`).filter(found => found.level === 'error' && !shown.some(field => found.path === `${list}[${index}].${field}`));
    }

    /** The issues of the options of the table. */
    get optionIssues(): IDesignIssue[] {
        return this.issues.filter(found => found.path.startsWith('options.') || found.path === 'primaryKeyName');
    }

    addColumn() {
        const column = newColumn(this.meta, this.design);
        this.design.columns.push(column);
        this.designChanged();
        setTimeout(() => {
            const input = document.querySelector(`[data-uid="${column.uid}"] input.td-col-name`) as HTMLInputElement;
            input?.focus();
            input?.select();
        });
    }

    addPreset(key: string) {
        const made = presetColumns(this.meta, this.design, key);
        this.design.columns.push(...made);
        this.designChanged();
    }

    removeColumn(column: IColumnDesign) {
        removeColumn(this.design, column);
        this.expanded.delete(column.uid);
        this.designChanged();
    }

    duplicateColumn(column: IColumnDesign, index: number) {
        this.design.columns.splice(index + 1, 0, duplicateColumn(this.design, column));
        this.designChanged();
    }

    moveColumn(index: number, delta: number) {
        this.design.columns = moveItem(this.design.columns, index, delta);
        this.designChanged();
    }

    toggleExpanded(column: IColumnDesign) {
        if (this.expanded.has(column.uid)) this.expanded.delete(column.uid);
        else this.expanded.add(column.uid);
    }

    /** The name of a column changed : what names it follows. */
    renamed(column: IColumnDesign, name: string) {
        renameColumn(this.design, column, name, column.name);
        this.designChanged();
    }

    typeChosen(column: IColumnDesign, index: number, value: string) {
        if (value === '__custom__') {
            this.design.columns[index] = {
                ...applyType(this.meta, column, ''),
                type: '',
            };
            this.expanded.add(column.uid);
            this.designChanged();
            setTimeout(() => (document.querySelector(`[data-path="columns[${index}].type-custom"]`) as HTMLInputElement)?.focus(), 30);
            return;
        }
        this.design.columns[index] = applyType(this.meta, column, value);
        this.designChanged();
    }

    togglePrimaryKey(column: IColumnDesign) {
        setPrimaryKey(column, !column.primaryKey);
        this.designChanged();
    }

    toggleAutoIncrement(column: IColumnDesign) {
        setAutoIncrement(this.meta, this.design, column, !column.autoIncrement);
        this.designChanged();
    }

    toggleNullable(column: IColumnDesign) {
        if (column.primaryKey && column.nullable === false) return;
        column.nullable = !column.nullable;
        if (!column.nullable && column.default?.kind === 'null') column.default = { kind: 'none' };
        this.designChanged();
    }

    toggleUnique(column: IColumnDesign) {
        column.unique = !column.unique;
        this.designChanged();
    }

    setDefaultKind(column: IColumnDesign, kind: 'none' | 'null' | 'value' | 'expression') {
        column.default = {
            kind,
            value: kind === 'value' || kind === 'expression' ? column.default?.value || '' : undefined,
        };
        this.designChanged();
    }

    useExpression(column: IColumnDesign, expression: string) {
        column.default = {
            kind: 'expression',
            value: expression,
        };
        this.designChanged();
    }

    toggleComputed(column: IColumnDesign) {
        column.computed = column.computed
            ? null
            : {
                expression: '',
                stored: !!this.features?.computedStored,
            };
        if (column.computed) {
            column.default = { kind: 'none' };
            column.autoIncrement = false;
            // MariaDB says nothing of NULL for a computed column.
            if (this.meta.kind === 'MARIA_DB') column.nullable = true;
        }
        this.designChanged();
    }

    identityOf(column: IColumnDesign) {
        column.identity = column.identity || {
            always: false,
            start: null,
            increment: null,
        };
        return column.identity;
    }

    addValue(column: IColumnDesign) {
        const value = (this.newValue[column.uid] || '').trim();
        if (!value) return;
        const values = column.values || [];
        if (!values.includes(value)) column.values = [...values, ...value.split(',').map(each => each.trim()).filter(each => each && !values.includes(each))];
        this.newValue[column.uid] = '';
        this.designChanged();
    }

    removeValue(column: IColumnDesign, value: string) {
        column.values = (column.values || []).filter(each => each !== value);
        this.designChanged();
    }

    /** Whether the type of a column is a date of MySQL, which can be set on every change. */
    isTimeOfChange(column: IColumnDesign): boolean {
        const name = this.typeOf(column)?.name;
        return name === 'TIMESTAMP' || name === 'DATETIME';
    }

    isNumber(column: IColumnDesign): boolean {
        return ['integer', 'decimal', 'float'].includes(this.typeOf(column)?.group);
    }

    isText(column: IColumnDesign): boolean {
        return this.typeOf(column)?.group === 'text';
    }

    get dateColumns(): string[] {
        return this.design.columns.filter(column => this.typeOf(column)?.name === 'date').map(column => column.name);
    }

    get columnNames(): string[] {
        return this.design.columns.map(column => column.name).filter(Boolean);
    }

    get mongoTypes(): string[] {
        return this.isMongo ? this.meta.types.map(type => type.name) : [];
    }

    /** The names of the tables a foreign key may refer to : those of the database, and this one. */
    get tableNames(): string[] {
        const names = [...(this.ctx?.tables || [])];
        if (this.design?.name && !names.includes(this.design.name)) names.push(this.design.name);
        return names;
    }

    private get choices() {
        if (this.choicesOf?.meta !== this.meta) {
            const methods = this.meta?.indexMethods || [];
            this.choicesOf = {
                meta: this.meta,
                indexMethods: [
                    { label: this.isMongo ? 'ascending / descending' : `default (${methods[0]})`, value: '' },
                    ...methods.slice(1).map(method => ({ label: method, value: method })),
                ],
                itemTypes: [
                    { label: 'anything', value: '' },
                    ...this.mongoTypes.map(name => ({ label: name, value: name })),
                ],
            };
        }
        return this.choicesOf;
    }

    get indexMethods(): IChoice[] {
        return this.choices.indexMethods;
    }

    /** The types the items of an array of MongoDB may have. */
    get itemTypes(): IChoice[] {
        return this.choices.itemTypes;
    }

    defaultKindsOf(column: IColumnDesign): IChoice[] {
        return !column.nullable || column.primaryKey ? this.defaultKindsNotNull : this.defaultKinds;
    }

    /** A field of MongoDB typed or chosen for an index. */
    addIndexPath(index: IIndexDesign, path: string) {
        this.addIndexColumn(index, (path || '').trim());
        this.newPath[index.uid] = '';
    }

    // </editor-fold>

    // <editor-fold desc="Design : indexes, keys and checks">

    addIndex(unique = false) {
        this.design.indexes.push(newIndex([], unique));
        this.designChanged();
    }

    removeIndex(index: number) {
        this.design.indexes.splice(index, 1);
        this.designChanged();
    }

    addIndexColumn(index: IIndexDesign, name: string) {
        if (!name || index.columns.some(part => part.name === name)) return;
        index.columns.push({
            name,
            order: 'ASC',
        });
        this.designChanged();
    }

    removeIndexColumn(index: IIndexDesign, at: number) {
        index.columns.splice(at, 1);
        this.designChanged();
    }

    flipOrder(index: IIndexDesign, at: number) {
        const part = index.columns[at];
        part.order = part.order === 'DESC' ? 'ASC' : 'DESC';
        this.designChanged();
    }

    indexPlaceholder(index: IIndexDesign): string {
        return suggestedIndexName(this.meta, this.design, index);
    }

    freeColumns(index: IIndexDesign): string[] {
        return this.columnNames.filter(name => !index.columns.some(part => part.name === name));
    }

    addForeignKey() {
        this.design.foreignKeys.push(newForeignKey());
        this.designChanged();
    }

    removeForeignKey(index: number) {
        this.design.foreignKeys.splice(index, 1);
        this.designChanged();
    }

    /** The columns of a foreign key changed : one column of the other table each. */
    keyColumnsChanged(key: IForeignKeyDesign) {
        const refColumns = key.refColumns || [];
        key.refColumns = key.columns.map((_, at) => refColumns[at] || '');
        this.designChanged();
    }

    /** The table a key refers to changed : its columns are read for the suggestions, and its key is the first one.
     * A table of a database with schemas is listed as `schema.table` : the schema goes to its field. */
    async refTableChanged(key: IForeignKeyDesign) {
        let table = (key.refTable || '').trim();
        const dot = table.indexOf('.');
        if (this.meta.defaultSchema && dot > 0 && this.ctx.tables.includes(table)) {
            key.refSchema = table.slice(0, dot);
            key.refTable = table = table.slice(dot + 1);
        }
        this.designChanged();
        if (!table || this.refColumns[table]) return this.fillRefColumns(key);
        if (table === this.design.name) {
            this.refColumns[table] = this.columnNames;
            return this.fillRefColumns(key);
        }
        const listed = key.refSchema ? `${key.refSchema}.${table}` : table;
        const found = this.ctx.tables.find(name => name === listed || name === table);
        if (!found) return;
        try {
            const res: any = await this.instanceS.getSchemaByInstanceName(this.ctx.instanceName, this.ctx.database, found).toPromise();
            const fields: any[] = res?.data?.fields || [];
            this.refColumns[table] = fields.map(field => field.name);
            this.fillRefColumns(key, fields.filter(field => field.isPrimaryKey).map(field => field.name));
        } catch (_e) {
            this.refColumns[table] = [];
        }
        this.cd.detectChanges();
    }

    private fillRefColumns(key: IForeignKeyDesign, keys: string[] = []) {
        if (!key.refColumns.some(Boolean) && key.columns.length && keys.length === key.columns.length) {
            key.refColumns = keys.slice();
            this.designChanged();
        }
    }

    columnsOfRef(key: IForeignKeyDesign): string[] {
        return this.refColumns[(key.refTable || '').trim()] || [];
    }

    addCheck() {
        this.design.checks.push(newCheck());
        this.designChanged();
    }

    removeCheck(index: number) {
        this.design.checks.splice(index, 1);
        this.designChanged();
    }

    // </editor-fold>

    // <editor-fold desc="Design : making the table">

    async copy(text: string) {
        const ok = await this.generalS.copyToClipboard(text || '');
        if (ok) this.notificationS.showSuccess('The script is copied.');
        else this.notificationS.showError('Unable to copy to the clipboard.');
    }

    /** The script of the design, in the editor of scripts : what is there stays, the design is added after it. */
    async toScript() {
        const made = await this.generate();
        if (!made?.valid) return;
        const kept = (this.script || '').trim();
        this.script = kept && kept !== this.meta.example.trim() ? `${kept}\n\n${made.script}` : made.script;
        this.tab = 'script';
        this.cd.detectChanges();
        this.scriptEditor?.setValue(this.script);
        this.saveDraftSoon();
        this.splitSoon();
    }

    /** Makes the table, or changes the table there is. */
    async save() {
        if (this.isEdit) await this.applyChanges();
        else await this.createTable();
    }

    /** Changes the table there is into the design : after a question when a change can lose data, and when the table
     * changed on the server since it was read. Then the schema of API Maker of the table follows it. */
    async applyChanges() {
        clearTimeout(this.generateTimer);
        const made = await this.generate();
        if (!made) return;
        if (!made.valid) {
            if (this.errors.length) this.goTo(this.errors[0]);
            return;
        }
        if (!made.statements?.length) {
            this.notificationS.showInfo('Nothing to change : the design is the table as it is.');
            return;
        }
        const risky = this.riskyChanges;
        const go = async () => {
            if (!await this.stillAsRead()) return;
            await this.runChanges(made);
        };
        if (!risky.length) return go();
        const lines = risky.slice(0, 8).map(change => `• ${this.escape(this.changeWhat(change))} <b>${this.escape(change.name)}</b>${change.detail ? ' : ' + this.escape(change.detail) : ''}`);
        const warnings = this.warnings.filter(found => found.message).slice(0, 4).map(found => `<br><i class="fas fa-exclamation-triangle"></i> ${this.escape(found.message)}`);
        this.confirmationService.confirm({
            header: 'Change the table ?',
            icon: 'pi pi-exclamation-triangle',
            message: `These changes can lose data, or fail on the rows there are :<br><br>${lines.join('<br>')}${risky.length > 8 ? `<br>… and ${risky.length - 8} more` : ''}${warnings.join('')}`,
            acceptLabel: 'Apply',
            rejectLabel: 'Cancel',
            accept: () => go(),
        });
    }

    /** Whether the table is still the one the design was read from, else whether the person goes on anyway. */
    private async stillAsRead(): Promise<boolean> {
        let now: ITableDesign;
        try {
            const res = await this.instanceS.describeTable(this.ctx.instanceName, {
                database: this.ctx.database,
                table: this.ctx.table,
            });
            now = fromServer(res.data.design);
        } catch (_e) {
            // A table which can not be read again is changed as it was read : the statements say what fails.
            return true;
        }
        if (!isChanged(this.meta, this.original, now)) return true;
        return new Promise<boolean>((resolve) => {
            this.confirmationService.confirm({
                header: 'The table changed',
                icon: 'pi pi-exclamation-triangle',
                message: `${this.escape(this.original.name)} changed on the server since the designer read it. Apply your changes anyway, or read it again (your changes are lost) ?`,
                acceptLabel: 'Apply anyway',
                rejectLabel: 'Read it again',
                accept: () => resolve(true),
                reject: async () => {
                    resolve(false);
                    if (await this.readTable()) this.designChanged(true);
                },
            });
        });
    }

    private async runChanges(made: IGenerated) {
        this.loading.create = true;
        try {
            const listed = this.listedName(this.original);
            const record = this.recordOf('ALTER_TABLE', this.listedName(this.design), recordedSummary(this.meta, 'edit', this.design, listed, this.changes));
            const report = await this.run(made.script, {
                stopOnError: true,
                atomic: !!this.features?.transactions,
            }, record);
            if (!report) return;
            if (report.failed) {
                this.script = made.script;
                this.tab = 'script';
                this.cd.detectChanges();
                this.scriptEditor?.setValue(this.script);
                this.showReport(report);
                this.recorderS?.told(report);
                return;
            }
            const before = this.listedName(this.original);
            const after = this.listedName(this.design);
            this.notificationS.showSuccess(`The ${this.what} ${this.design.name} is changed.`);
            this.recorderS?.told(report);
            this.changed.emit();
            const renames = renamesOf(this.design);
            this.ctx.table = after;
            await this.followSchema(after, renames, before !== after ? before : '');
        } finally {
            this.loading.create = false;
            this.cd.detectChanges();
        }
    }

    // </editor-fold>

    // <editor-fold desc="The schema of API Maker follows the table">

    /** The schema of API Maker of a table which changed, or was made : changed to say what the table says, saved
     * at once, shown to the person first, or left, as the person chose. A table without a schema gets one only when
     * it was just made, and the person wants it. */
    private async followSchema(table: string, renames: { from: string; to: string }[], renamedFrom: string) {
        this.syncChoice = this.schemaSyncS.choice;
        // A table renamed always takes its schema along : a schema named for a table which is gone serves nothing.
        if (this.syncChoice === 'never' && !renamedFrom) {
            this.hideModal();
            return;
        }
        this.loading.sync = true;
        this.cd.detectChanges();
        let answer: ISchemaSyncAnswer;
        try {
            const res = await this.instanceS.syncSchema(this.ctx.instanceName, {
                database: this.ctx.database,
                table,
                renames,
                renamedFrom,
            });
            answer = res.data;
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The schema of the table could not be changed : change it by hand.');
            this.hideModal();
            return;
        } finally {
            this.loading.sync = false;
            this.cd.detectChanges();
        }
        const unchanged = answer.schemaId && answer.after === answer.before;
        // The schema of a renamed table moves to the new name with its code as it is, when there is nothing to review
        // or the person said never to change it.
        if (this.movesSchema(answer) && (unchanged || this.syncChoice === 'never')) {
            await this.saveSchema(answer, answer.before);
            return;
        }
        if (unchanged || this.syncChoice === 'never' || (!answer.schemaId && this.isEdit)) {
            this.hideModal();
            return;
        }
        if (this.syncChoice === 'auto') {
            await this.saveSchema(answer, answer.after);
            return;
        }
        this.syncEditor = null;
        this.syncAnswer = answer;
        this.rememberSync = false;
        // The editor comes with the answer : it shows the two codes once its page is ready (syncEditorReady).
        this.cd.detectChanges();
    }

    /** The editor of the schema is ready : the schema as it is on the left, as it will be on the right, where the
     * person may change it. A new schema has no left side : its code is shown in one column, every line new. */
    syncEditorReady(editor: MonacoEditorC) {
        // The editor holds settings (`typesFor="settings"`) : it asks for its own types, those of the code of a schema.
        this.syncEditor = editor;
        const answer = this.syncAnswer;
        if (answer) editor.initDiffEditor(answer.before || '', answer.after, 'typescript', false, false, !!answer.before);
    }

    /** The code of the schema the person accepts : the one of the editor, with what they changed in it. */
    private get acceptedCode(): string {
        const edited = this.syncEditor?.editorDiff?.getModel?.()?.modified?.getValue?.();
        return typeof edited === 'string' && edited.trim() ? edited : this.syncAnswer?.after;
    }

    async acceptSync() {
        if (!this.syncAnswer) return;
        if (this.rememberSync) this.schemaSyncS.choice = 'auto';
        await this.saveSchema(this.syncAnswer, this.acceptedCode);
    }

    /** The schema was found by the old name of the table : it is renamed with the table. */
    movesSchema(answer: ISchemaSyncAnswer): boolean {
        return !!answer?.schemaId && !!answer.renamedFrom;
    }

    async skipSync() {
        if (this.rememberSync) this.schemaSyncS.choice = 'never';
        const answer = this.syncAnswer;
        // Not now keeps the code of the schema, not its old name : it still follows the renamed table.
        if (this.movesSchema(answer)) {
            await this.saveSchema(answer, answer.before);
            return;
        }
        this.syncAnswer = null;
        this.hideModal();
    }

    private async saveSchema(answer: ISchemaSyncAnswer, code: string) {
        this.loading.sync = true;
        this.cd.detectChanges();
        try {
            const res: any = await this.schemaSyncS.save(this.ctx.instanceName, this.ctx.database, answer, code);
            const warnings = (res?.warnings || []).map((warning: any) => warning.message).filter(Boolean);
            // Named by its table, as the dialog of a table and its schema names it : its own name is a folder of git
            const table = answer.collectionName || this.ctx.table || '';
            const moved = this.movesSchema(answer) && code === answer.before;
            this.notificationS.showSuccess(
                moved ? `The schema of ${answer.renamedFrom} now follows ${table}.`
                    : answer.schemaId ? `The schema of ${table} is updated to follow the table.` : `The schema of ${table} is made.`,
            );
            for (const warning of warnings.slice(0, 3)) this.notificationS.showWarning(warning);
            this.syncAnswer = null;
            this.changed.emit();
            this.hideModal();
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The schema could not be saved : its code is in the editor, change it and try again.');
        } finally {
            this.loading.sync = false;
            this.cd.detectChanges();
        }
    }

    // </editor-fold>

    // <editor-fold desc="Design : making a new table">

    /** Makes the table : the script the server writes for the design runs, and the list of tables is read again. */
    async createTable() {
        clearTimeout(this.generateTimer);
        const made = await this.generate();
        if (!made) return;
        if (!made.valid) {
            if (this.errors.length) this.goTo(this.errors[0]);
            return;
        }
        this.loading.create = true;
        try {
            const listed = this.listedName(this.design);
            const record = this.recordOf('CREATE_TABLE', listed, recordedSummary(this.meta, 'create', this.design, listed));
            const report = await this.run(made.script, {
                stopOnError: true,
                atomic: !!this.features?.transactions,
            }, record);
            if (!report) return;
            if (report.failed) {
                // What failed is shown in the editor of scripts, at its line.
                this.script = made.script;
                this.tab = 'script';
                this.cd.detectChanges();
                this.scriptEditor?.setValue(this.script);
                this.showReport(report);
                this.recorderS?.told(report);
                return;
            }
            this.notificationS.showSuccess(`The ${this.what} ${this.design.name} is made.`);
            this.recorderS?.told(report);
            this.forgetDraft();
            this.changed.emit();
            await this.followSchema(this.listedName(this.design), [], '');
        } finally {
            this.loading.create = false;
            this.cd.detectChanges();
        }
    }

    // </editor-fold>

    // <editor-fold desc="Script">

    previewReady(editor: any) {
        this.previewEditor = editor;
        if (this.meta) editor.setLanguage?.(this.meta.language);
        if (this.generated) editor.setValue(this.generated.valid ? this.generated.script : this.placeholderScript());
    }

    scriptReady(editor: any) {
        this.scriptEditor = editor;
        if (this.meta) editor.setLanguage?.(this.meta.language);
        editor.setValue(this.script || '');
        editor.onDidChangeModelContent(() => this.zone.run(() => {
            this.script = editor.getValue();
            this.saveDraftSoon();
            this.splitSoon();
        }));
        editor.addAction({
            id: 'am-run-script',
            label: 'Run the script',
            keybindings: [KEY.ctrlCmd | KEY.enter],
            run: () => this.zone.run(() => this.runScript()),
        });
    }

    insertExample() {
        const example = this.meta?.example || '';
        const kept = (this.script || '').trim();
        this.script = kept ? `${kept}\n\n${example}` : example;
        this.scriptEditor?.setValue(this.script);
        this.splitSoon();
    }

    clearScript() {
        this.script = '';
        this.report = null;
        this.scriptEditor?.setValue('');
        this.clearDecorations();
        this.splitSoon();
    }

    private splitSoon() {
        clearTimeout(this.splitTimer);
        this.splitTimer = setTimeout(() => this.split().then(), 450);
    }

    /** The statements of the script, as they would run. */
    async split() {
        if (!this.ctx || !this.script?.trim()) {
            this.statements = [];
            this.problem = null;
            this.cd.detectChanges();
            return;
        }
        try {
            const res = await this.instanceS.splitScript(this.ctx.instanceName, this.script);
            this.statements = res.data.statements || [];
            this.problem = res.data.problem;
            if (this.problem?.line) {
                this.decorate([{
                    line: this.problem.line,
                    ok: false,
                }]);
            } else if (!this.report) this.clearDecorations();
        } catch (_e) {
            // The list of statements is a help : a script which can not be split now is split when it runs.
        }
        this.cd.detectChanges();
    }

    /** Runs the script of the editor, after a question when it removes or empties something. */
    async runScript() {
        const script = this.script || '';
        if (!script.trim() || this.loading.run) return;
        await this.split();
        if (this.problem) {
            this.notificationS.showError(this.problem.message);
            return;
        }
        const removing = destructiveStatements(this.statements.map(statement => statement.text));
        const go = async () => {
            const report = await this.run(script, {
                stopOnError: this.stopOnError,
                atomic: this.atomic && !!this.features?.transactions,
            }, this.recordOf('RUN_SCRIPT'));
            if (!report) return;
            this.showReport(report);
            this.recorderS?.told(report);
        };
        if (!removing.length) return go();
        this.confirmationService.confirm({
            header: 'Remove what is there ?',
            icon: 'pi pi-exclamation-triangle',
            message: `This script removes or empties what is in ${this.ctx.database} :<br><br>${removing.slice(0, 6).map(text => `• ${this.escape(statementSummary(text))}`).join('<br>')}${removing.length > 6 ? `<br>… and ${removing.length - 6} more` : ''}`,
            acceptLabel: 'Run it',
            rejectLabel: 'Cancel',
            accept: () => go(),
        });
    }

    private escape(text: string): string {
        return text.replace(/[&<>"']/g, character => ({
            '&': '&amp;',
            '<': '&lt;',
            '>': '&gt;',
            '"': '&quot;',
            '\'': '&#39;',
        })[character]);
    }

    /** Runs a script on the database of the designer : with `record`, what ran and changed something is recorded into a
     * migration script. The caller tells the person where (`recorderS.told`) once it said what the script did. */
    private async run(script: string, options: { stopOnError: boolean; atomic: boolean }, record?: IRecordRequest): Promise<IScriptReport> {
        this.loading.run = true;
        this.cd.detectChanges();
        try {
            const res = await this.instanceS.runScript(this.ctx.instanceName, {
                database: this.ctx.database,
                script,
                ...options,
                ...(record ? { record } : {}),
            });
            const report = res.data;
            if (report.done || report.transaction === 'committed') this.changed.emit();
            return report;
        } catch (e) {
            const error = e?.error?.errors?.[0] || e?.error;
            if (error?.line) {
                this.decorate([{
                    line: error.line,
                    ok: false,
                }]);
            }
            this.notificationS.showErrorFromResponse(e.error || e, 'Unable to run the script.');
            return null;
        } finally {
            this.loading.run = false;
            this.cd.detectChanges();
        }
    }

    private showReport(report: IScriptReport) {
        this.report = report;
        const failed = report.statements.findIndex(statement => statement.status === 'failed');
        this.openResult = failed >= 0 ? failed : report.statements.findIndex(statement => statement.rows?.length);
        if (this.openResult < 0) this.openResult = null;
        this.decorate(report.statements.map(statement => ({
            line: statement.status === 'failed' ? errorLine(statement) : statement.line,
            ok: statement.status === 'done',
            skipped: statement.status === 'skipped' || statement.status === 'rolledBack',
        })));
        if (failed >= 0) this.reveal(errorLine(report.statements[failed]));
        if (report.failed) this.notificationS.showError(reportSentence(report));
        else this.notificationS.showSuccess(reportSentence(report));
        this.cd.detectChanges();
    }

    get reportLine(): string {
        return this.report ? reportSentence(this.report) : '';
    }

    errorLineOf(statement: IScriptStatementView): number {
        return errorLine(statement);
    }

    reveal(line: number) {
        this.scriptEditor?.revealLineInCenter(line);
        this.scriptEditor?.setSelection({
            startLineNumber: line,
            startColumn: 1,
            endLineNumber: line,
            endColumn: 1,
        });
        this.scriptEditor?.focus();
    }

    toggleResult(index: number) {
        this.openResult = this.openResult === index ? null : index;
    }

    private decorate(lines: { line: number; ok: boolean; skipped?: boolean }[]) {
        if (!this.scriptEditor) return;
        const made = lines.map(({ line, ok, skipped }) => ({
            range: {
                startLineNumber: line,
                startColumn: 1,
                endLineNumber: line,
                endColumn: 1,
            },
            options: {
                isWholeLine: !ok && !skipped,
                className: !ok && !skipped ? 'amSqlErrLine' : undefined,
                linesDecorationsClassName: skipped ? 'amSqlSkipGutter' : ok ? 'amSqlOkGutter' : 'amSqlErrGutter',
            },
        }));
        this.decorations = this.scriptEditor.deltaDecorations(this.decorations, made) || [];
    }

    private clearDecorations() {
        if (this.scriptEditor && this.decorations.length) this.decorations = this.scriptEditor.deltaDecorations(this.decorations, []) || [];
    }

    statusIcon(status: string): string {
        switch (status) {
        case 'done': return 'fas fa-check-circle';
        case 'failed': return 'fas fa-times-circle';
        case 'rolledBack': return 'fas fa-undo-alt';
        default: return 'far fa-circle';
        }
    }

    // </editor-fold>

    ngOnDestroy(): void {
        clearTimeout(this.generateTimer);
        clearTimeout(this.draftTimer);
        clearTimeout(this.splitTimer);
    }
}
