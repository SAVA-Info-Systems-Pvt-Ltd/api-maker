/**
 * The table designer, without Angular : what a new table starts with, the columns a person adds with one click, what
 * a type takes when it is chosen, the design as the server is sent it, and how what the server answers is shown.
 *
 * The server (`am_ddl`) checks a design and writes its script : this module only keeps the design in a form the
 * page edits, and never decides what a database takes. It is plain TypeScript, compiled and run by the tests of
 * `tests/table-designer`.
 *
 * A table there is is edited the same way : the server reads it into a design whose items say the names they have on
 * the server (`originalName`), and writes the statements which change it into the edited design. This module says
 * what changed column by column, what was removed (and puts it back), and fills a design with the columns a schema
 * of API Maker asks for.
 */

// ── What the server says about a kind of database (`GET table-designer/:instance/meta`) ────────────────────────

export type TDatabaseKind = 'MONGO_DB' | 'MYSQL_DB' | 'MARIA_DB' | 'POSTGRE_SQL_DB';

export interface IBounds {
    min: number;
    max: number;
    default: number | null;
}

export interface ITypeParams {
    kind: 'none' | 'length' | 'precision' | 'decimal' | 'values';
    length?: IBounds;
    precision?: IBounds;
    scale?: IBounds;
    required?: boolean;
    most?: number;
    /** The precision and the scale are written in places of their own (`INTERVAL DAY(2) TO SECOND(6)`). */
    apart?: boolean;
}

export interface IDataTypeMeta {
    name: string;
    group: string;
    params: ITypeParams;
    autoIncrement: boolean;
    serial: boolean;
    unsigned: boolean;
    collatable: boolean;
    maxLength: boolean;
    keyed: 'yes' | 'prefix' | 'no';
    note: string;
    since: string | null;
    deprecated: boolean;
}

export interface IDesignerFeatures {
    primaryKey: boolean;
    autoIncrement: boolean;
    identityAlways: boolean;
    identityIncrement: boolean;
    unsigned: boolean;
    arrays: boolean;
    defaults: boolean;
    onUpdateCurrentTimestamp: boolean;
    computed: boolean;
    computedStored: boolean;
    checks: boolean;
    foreignKeys: boolean;
    onUpdateActions: boolean;
    comments: boolean;
    charset: boolean;
    collation: boolean;
    partialIndexes: boolean;
    indexPrefix: boolean;
    engine: boolean;
    tablespace: boolean;
    unlogged: boolean;
    ifNotExists: boolean;
    primaryKeyName: boolean;
    fieldLimits: boolean;
    collectionOptions: boolean;
    transactions: boolean;
}

export interface IDesignerMeta {
    kind: TDatabaseKind;
    label: string;
    sql: boolean;
    types: IDataTypeMeta[];
    groups: { name: string; label: string }[];
    aliases: { [alias: string]: string };
    indexMethods: string[];
    onDelete: string[];
    onUpdate: string[];
    defaultExpressions: string[];
    suggestions: { engines: string[]; charsets: string[]; collations: string[] };
    features: IDesignerFeatures;
    databaseOptions: string[];
    longestName: number;
    nameInBytes: boolean;
    defaultSchema: string | null;
    language: string;
    example: string;
    batchSeparator: string;
    instanceName?: string;
    firstCollection?: string;
}

// ── A design, as the page edits it ─────────────────────────────────────────────────────────────────────────────

export type TDefaultKind = 'none' | 'null' | 'value' | 'expression';

export interface IColumnDesign {
    /** Who the column is for the page : names change while they are typed. Not sent. */
    uid: string;
    name: string;
    type: string;
    length?: number | null;
    lengthMax?: boolean;
    precision?: number | null;
    scale?: number | null;
    values?: string[];
    unsigned?: boolean;
    array?: boolean;
    nullable: boolean;
    primaryKey?: boolean;
    unique?: boolean;
    autoIncrement?: boolean;
    identity?: { always?: boolean; start?: number | null; increment?: number | null };
    default?: { kind: TDefaultKind; value?: string };
    onUpdateCurrentTimestamp?: boolean;
    computed?: { expression: string; stored: boolean } | null;
    comment?: string;
    charset?: string;
    collation?: string;
    check?: string;
    minimum?: number | null;
    maximum?: number | null;
    minLength?: number | null;
    pattern?: string;
    items?: string;
    /** The name it has on the server, for a column of a table there is. */
    originalName?: string;
    /** What the server calls the key of its unique values, and whether that key is a constraint or an index. */
    uniqueName?: string;
    uniqueKind?: 'constraint' | 'index';
    /** The foreign keys of other tables which refer to it : no database removes it while they do. */
    referredBy?: { table: string; name: string }[];
}

export interface IIndexColumnDesign {
    name: string;
    order: 'ASC' | 'DESC';
    length?: number | null;
}

export interface IIndexDesign {
    uid: string;
    name?: string;
    columns: IIndexColumnDesign[];
    unique: boolean;
    method?: string;
    where?: string;
    originalName?: string;
    /** A unique key the server keeps as a constraint. */
    constraint?: boolean;
}

export interface IForeignKeyDesign {
    uid: string;
    name?: string;
    columns: string[];
    refSchema?: string;
    refTable: string;
    refColumns: string[];
    onDelete?: string;
    onUpdate?: string;
    originalName?: string;
}

export interface ICheckDesign {
    uid: string;
    name?: string;
    expression: string;
    originalName?: string;
}

export interface ITableOptions {
    engine?: string;
    charset?: string;
    collation?: string;
    tablespace?: string;
    unlogged?: boolean;
    capped?: boolean;
    size?: number | null;
    max?: number | null;
    validationLevel?: string;
    validationAction?: string;
    strict?: boolean;
    timeField?: string;
    metaField?: string;
    granularity?: string;
    expireAfterSeconds?: number | null;
    clustered?: boolean;
    locale?: string;
    strength?: number | null;
}

export interface ITableDesign {
    name: string;
    schema?: string;
    comment?: string;
    ifNotExists: boolean;
    columns: IColumnDesign[];
    primaryKeyName?: string;
    indexes: IIndexDesign[];
    foreignKeys: IForeignKeyDesign[];
    checks: ICheckDesign[];
    options: ITableOptions;
    /** The name and the schema of a table there is, on the server. */
    originalName?: string;
    originalSchema?: string;
    /** A collection whose validator checks more than the designer shows : its fields are not changed. */
    validatorKept?: boolean;
}

// ── What the server answers ────────────────────────────────────────────────────────────────────────────────────

export interface IDesignIssue {
    level: 'error' | 'warning';
    path: string;
    message: string;
}

export interface IGenerated {
    script: string;
    statements: string[];
    issues: IDesignIssue[];
    valid: boolean;
}

export interface IScriptStatementView {
    index?: number;
    line: number;
    text: string;
    truncated: boolean;
    status?: 'done' | 'failed' | 'rolledBack' | 'skipped';
    millis?: number;
    rows?: any[];
    rowCount?: number;
    affected?: number | null;
    notices?: string[];
    error?: { message: string; [key: string]: any };
}

/** Where the statements which ran went, when the page was asked to record them into a migration script (`record`). */
export interface IRecordedInto {
    /** The migration script : made for this change (`created`), and how many changes it holds now. */
    recorded?: { script: string; scriptId: string; created: boolean; changeId: string; summary: string; changes: number };
    /** Why the change is not in the script : the change itself was made. */
    recordError?: string;
    /** Nothing to record : the statements which ran only read. */
    recordSkipped?: string;
}

export interface IScriptReport extends IRecordedInto {
    statements: IScriptStatementView[];
    done: number;
    failed: number;
    rolledBack: number;
    skipped: number;
    millis: number;
    transaction: 'committed' | 'rolledBack' | null;
}

export interface IScriptProblem {
    message: string;
    line?: number;
}

/** A change a new design makes to a table or a database, for the person to read before it runs. */
export interface IChange {
    what: 'table' | 'column' | 'primaryKey' | 'index' | 'foreignKey' | 'check' | 'option' | 'database';
    action: 'add' | 'drop' | 'rename' | 'change';
    name: string;
    detail: string;
    path: string;
    /** Data can be lost, or the statement fail on the rows there are. */
    risky: boolean;
}

export interface IAltered extends IGenerated {
    changes: IChange[];
}

/** A table there is, as the server read it. */
export interface ITableDescription {
    design: any;
    notes: string[];
    kind: TDatabaseKind;
}

/** A database there is, as the server read it. */
export interface IDatabaseDescription {
    design: any;
    notes: string[];
    tables: string[];
    kind: TDatabaseKind;
}

/** The statements which remove a table or a database, what became of them, and the schemas of its tables. */
export interface IDropAnswer extends IGenerated, IRecordedInto {
    report?: IScriptReport;
    schemas?: { _id: string; collectionName: string }[];
}

export type TSyncWhat = 'missingInSchema' | 'missingInTable' | 'type' | 'required' | 'maxLength' | 'primaryKey' | 'autoIncrement';

/** What differs between a table and the schema API Maker keeps of it, for one column. */
export interface ISyncDifference {
    field: string;
    what: TSyncWhat;
    table: any;
    schema: any;
    message: string;
}

/** Whether a table says what its schema says. */
export interface ISyncStatus {
    table: string;
    schemaId: string;
    schemaName?: string;
    state: 'inSync' | 'differs' | 'tableMissing' | 'free' | 'unreadable';
    differences?: ISyncDifference[];
    /** The columns the schema asks for, where the table differs from it. */
    columns?: { [field: string]: any };
    message?: string;
}

/** The code of a schema changed to follow its table. */
export interface ISchemaSyncAnswer {
    schemaId: string | null;
    schemaName: string;
    collectionName: string;
    /** The old name of a table renamed, when its schema was found by it : the schema moves to the new name. */
    renamedFrom?: string | null;
    before: string;
    after: string;
    changed: string[];
    differences: ISyncDifference[];
}

// ── Making designs ─────────────────────────────────────────────────────────────────────────────────────────────

let uidCounter = 0;

/** A new id for an item of the page. */
export function uid(prefix = 'c'): string {
    uidCounter += 1;
    return `${prefix}${Date.now().toString(36)}${uidCounter.toString(36)}`;
}

/** The type of the list a name names, whatever the case of its letters, or an alias of it. */
export function findType(meta: IDesignerMeta, name: string): IDataTypeMeta | undefined {
    if (!name) return undefined;
    const wanted = name.trim().replace(/\s+/g, ' ').toLowerCase();
    const found = meta.types.find(type => type.name.toLowerCase() === wanted);
    if (found) return found;
    const alias = Object.keys(meta.aliases || {}).find(key => key.toLowerCase() === wanted);
    return alias ? meta.types.find(type => type.name === meta.aliases[alias]) : undefined;
}

/** The first of these names which is a type of the kind : the lists differ by database. */
function firstType(meta: IDesignerMeta, ...names: string[]): string {
    for (const name of names) {
        const found = findType(meta, name);
        if (found) return found.name;
    }
    return meta.types[0]?.name || '';
}

/** A name which is none of `taken` : `base`, else `base_2`, `base_3` ... (compared without the case of letters). */
export function uniqueName(base: string, taken: string[]): string {
    const lower = new Set(taken.map(name => (name || '').toLowerCase()));
    if (!lower.has(base.toLowerCase())) return base;
    let number = 2;
    while (lower.has(`${base}_${number}`.toLowerCase())) number += 1;
    return `${base}_${number}`;
}

/** A name as the kind writes its plain names. */
export function nameFor(meta: IDesignerMeta, name: string): string {
    return name;
}

/** The text type of a kind, with a length. */
function textColumn(meta: IDesignerMeta, length: number): Partial<IColumnDesign> {
    const type = firstType(meta, 'character varying', 'VARCHAR', 'string');
    const column: Partial<IColumnDesign> = { type };
    if (meta.kind !== 'MONGO_DB') column.length = length;
    return column;
}

/** A column with what every new column has. */
function column(fields: Partial<IColumnDesign>): IColumnDesign {
    return {
        uid: uid(),
        name: '',
        type: '',
        nullable: true,
        default: { kind: 'none' },
        ...fields,
    };
}

export interface IColumnPreset {
    key: string;
    label: string;
    icon: string;
    hint: string;
    /** The columns it adds : several for `timestamps`. */
    make: (meta: IDesignerMeta) => Partial<IColumnDesign>[];
}

/** The time a row was made, as each kind writes its default. */
function nowColumn(meta: IDesignerMeta, name: string): Partial<IColumnDesign> {
    switch (meta.kind) {
    case 'MYSQL_DB':
    case 'MARIA_DB':
        return {
            name,
            type: 'DATETIME',
            nullable: false,
            default: {
                kind: 'expression',
                value: 'CURRENT_TIMESTAMP',
            },
        };
    case 'POSTGRE_SQL_DB':
        return {
            name,
            type: 'timestamp with time zone',
            nullable: false,
            default: {
                kind: 'expression',
                value: 'now()',
            },
        };
    default:
        return {
            name,
            type: 'date',
            nullable: false,
        };
    }
}

/** The key a new table starts with : a number the database gives. */
export function idColumn(meta: IDesignerMeta, name = 'id'): Partial<IColumnDesign> {
    const named = nameFor(meta, name);
    switch (meta.kind) {
    case 'MYSQL_DB':
    case 'MARIA_DB':
        return {
            name: named,
            type: 'BIGINT',
            unsigned: true,
            primaryKey: true,
            autoIncrement: true,
            nullable: false,
        };
    case 'POSTGRE_SQL_DB':
        return {
            name: named,
            type: 'bigint',
            primaryKey: true,
            autoIncrement: true,
            nullable: false,
        };
    default:
        return {
            name: '_id',
            type: 'objectId',
            nullable: false,
        };
    }
}

/** The columns a person adds with one click. */
export const COLUMN_PRESETS: IColumnPreset[] = [
    {
        key: 'id',
        label: 'Auto number key',
        icon: 'fas fa-key',
        hint: 'A primary key the database numbers',
        make: meta => [idColumn(meta)],
    },
    {
        key: 'uuid',
        label: 'UUID key',
        icon: 'fas fa-fingerprint',
        hint: 'A primary key of random unique ids',
        make: (meta) => {
            const name = nameFor(meta, 'id');
            switch (meta.kind) {
            case 'POSTGRE_SQL_DB':
                return [{
                    name,
                    type: 'uuid',
                    primaryKey: true,
                    nullable: false,
                    default: {
                        kind: 'expression',
                        value: 'gen_random_uuid()',
                    },
                }];
            case 'MARIA_DB':
                return [{
                    name,
                    type: 'UUID',
                    primaryKey: true,
                    nullable: false,
                    default: {
                        kind: 'expression',
                        value: 'UUID()',
                    },
                }];
            case 'MYSQL_DB':
                return [{
                    name,
                    type: 'CHAR',
                    length: 36,
                    primaryKey: true,
                    nullable: false,
                    default: {
                        kind: 'expression',
                        value: '(UUID())',
                    },
                }];
            default:
                return [{
                    name: 'uuid',
                    type: 'binData',
                    nullable: false,
                }];
            }
        },
    },
    {
        key: 'name',
        label: 'Name',
        icon: 'fas fa-font',
        hint: 'A text of up to 100 characters',
        make: meta => [{
            ...textColumn(meta, 100),
            name: nameFor(meta, 'name'),
            nullable: false,
        }],
    },
    {
        key: 'email',
        label: 'Email',
        icon: 'fas fa-at',
        hint: 'A unique address of up to 255 characters',
        make: meta => [{
            ...textColumn(meta, 255),
            name: nameFor(meta, 'email'),
            nullable: false,
            unique: true,
            pattern: meta.kind === 'MONGO_DB' ? '^.+@.+$' : undefined,
        }],
    },
    {
        key: 'flag',
        label: 'Yes / no',
        icon: 'fas fa-toggle-on',
        hint: 'A flag, false by default',
        make: (meta) => {
            const type = firstType(meta, 'BOOLEAN', 'boolean', 'bool');
            const name = nameFor(meta, 'is_active');
            if (meta.kind === 'MONGO_DB') {
                return [{
                    name: 'isActive',
                    type,
                    nullable: false,
                }];
            }
            return [{
                name,
                type,
                nullable: false,
                default: {
                    kind: 'value',
                    value: 'false',
                },
            }];
        },
    },
    {
        key: 'money',
        label: 'Amount',
        icon: 'fas fa-coins',
        hint: 'An exact number with 2 decimals',
        make: (meta) => {
            if (meta.kind === 'MONGO_DB') {
                return [{
                    name: 'amount',
                    type: 'decimal',
                    nullable: false,
                    minimum: 0,
                }];
            }
            const type = firstType(meta, 'numeric', 'DECIMAL', 'decimal');
            return [{
                name: nameFor(meta, 'amount'),
                type,
                precision: 12,
                scale: 2,
                nullable: false,
                default: {
                    kind: 'value',
                    value: '0',
                },
            }];
        },
    },
    {
        key: 'json',
        label: 'JSON document',
        icon: 'fas fa-code',
        hint: 'Any JSON, for data of no fixed form',
        make: (meta) => {
            const name = nameFor(meta, 'data');
            switch (meta.kind) {
            case 'MONGO_DB':
                return [{
                    name,
                    type: 'object',
                }];
            default:
                return [{
                    name,
                    type: firstType(meta, 'jsonb', 'JSON'),
                }];
            }
        },
    },
    {
        key: 'timestamps',
        label: 'Created & updated',
        icon: 'far fa-clock',
        hint: 'When a row was made and last changed',
        make: (meta) => {
            const made = nowColumn(meta, nameFor(meta, meta.kind === 'MONGO_DB' ? 'createdAt' : 'created_at'));
            const changed = nowColumn(meta, nameFor(meta, meta.kind === 'MONGO_DB' ? 'updatedAt' : 'updated_at'));
            if (meta.kind === 'MYSQL_DB' || meta.kind === 'MARIA_DB') changed.onUpdateCurrentTimestamp = true;
            return [made, changed];
        },
    },
    {
        key: 'reference',
        label: 'Reference',
        icon: 'fas fa-link',
        hint: 'The key of a row of another table',
        make: (meta) => {
            const id = idColumn(meta);
            const name = nameFor(meta, meta.kind === 'MONGO_DB' ? 'parentId' : 'parent_id');
            return [{
                name,
                type: id.type,
                unsigned: id.unsigned,
                precision: id.precision,
                nullable: true,
            }];
        },
    },
];

/** The type a new column has : a text of 255 characters. */
export function newColumn(meta: IDesignerMeta, design: ITableDesign): IColumnDesign {
    const name = uniqueName(nameFor(meta, 'column'), design.columns.map(each => each.name));
    return column({
        ...textColumn(meta, 255),
        name,
    });
}

/** The columns of a preset, named so that no name is there twice. */
export function presetColumns(meta: IDesignerMeta, design: ITableDesign, key: string): IColumnDesign[] {
    const preset = COLUMN_PRESETS.find(each => each.key === key);
    if (!preset) return [];
    const taken = design.columns.map(each => each.name);
    const made: IColumnDesign[] = [];
    for (const fields of preset.make(meta)) {
        const clean: Partial<IColumnDesign> = {};
        for (const [name, value] of Object.entries(fields)) if (value !== undefined) (clean as any)[name] = value;
        const name = uniqueName(clean.name || 'column', taken);
        taken.push(name);
        // A table has one primary key made by a preset : a second key column is a plain unique one.
        if (clean.primaryKey && design.columns.some(each => each.primaryKey)) {
            clean.primaryKey = false;
            clean.autoIncrement = false;
            clean.unique = true;
        }
        made.push(column({
            ...clean,
            name,
        }));
    }
    return made;
}

/** What a new table starts with. */
export function newDesign(meta: IDesignerMeta, name = ''): ITableDesign {
    const design: ITableDesign = {
        name,
        schema: meta.defaultSchema || undefined,
        comment: '',
        ifNotExists: meta.kind !== 'MONGO_DB',
        columns: [],
        indexes: [],
        foreignKeys: [],
        checks: [],
        options: {},
    };
    if (meta.kind === 'MYSQL_DB' || meta.kind === 'MARIA_DB') {
        design.options = {
            engine: 'InnoDB',
            charset: 'utf8mb4',
        };
    }
    if (meta.sql) design.columns.push(column(idColumn(meta)));
    return design;
}

/** What a type keeps of a column when the column is given it : the parameters of the old type go, the new type's
 * defaults come, and what the new type can not be is turned off. */
export function applyType(meta: IDesignerMeta, target: IColumnDesign, typeName: string): IColumnDesign {
    const type = findType(meta, typeName);
    const next: IColumnDesign = {
        ...target,
        type: type ? type.name : typeName,
    };
    next.length = null;
    next.lengthMax = false;
    next.precision = null;
    next.scale = null;
    if (!type) return next;
    const params = type.params;
    if (params.kind === 'length') {
        if (params.required) next.length = Math.min(255, params.length?.max ?? 255);
    } else if (params.kind === 'decimal' && !params.apart) {
        next.precision = params.precision?.default ?? Math.min(10, params.precision?.max ?? 10);
        next.scale = params.scale?.default ?? 0;
    } else if (params.kind === 'precision' && params.required) {
        next.precision = params.precision?.min ?? 1;
    }
    if (params.kind !== 'values' && meta.kind !== 'MONGO_DB') next.values = [];
    if (!type.unsigned) next.unsigned = false;
    if (!type.autoIncrement) next.autoIncrement = false;
    if (!type.collatable) {
        next.collation = '';
        next.charset = '';
    }
    if (type.serial) {
        next.autoIncrement = false;
        next.default = { kind: 'none' };
        next.nullable = false;
    }
    if (meta.kind === 'MONGO_DB') {
        if (type.group !== 'text') {
            next.minLength = null;
            next.pattern = '';
        }
        if (!['integer', 'decimal', 'float'].includes(type.group)) {
            next.minimum = null;
            next.maximum = null;
        }
        if (type.name !== 'array') next.items = '';
    }
    return next;
}

/** The type as the grid shows it : `VARCHAR(255)`, `numeric(12, 2)`, `ENUM(3)`, `integer[]`. */
export function typeLabel(meta: IDesignerMeta, target: IColumnDesign): string {
    const type = findType(meta, target.type);
    if (!type) return target.type || '—';
    let args: string[] = [];
    switch (type.params.kind) {
    case 'length':
        if (target.lengthMax) args = ['MAX'];
        else if (target.length != null) args = [`${target.length}`];
        break;
    case 'precision':
        if (target.precision != null) args = [`${target.precision}`];
        break;
    case 'decimal':
        if (target.precision != null) args = target.scale != null ? [`${target.precision}`, `${target.scale}`] : [`${target.precision}`];
        break;
    case 'values':
        args = [`${(target.values || []).length}`];
        break;
    }
    let label = args.length ? `${type.name}(${args.join(', ')})` : type.name;
    if (target.unsigned && type.unsigned) label += ' UNSIGNED';
    if (target.array) label += '[]';
    return label;
}

/** A column made a part of the primary key, or not : a key can not be NULL. */
export function setPrimaryKey(target: IColumnDesign, on: boolean): void {
    target.primaryKey = on;
    if (on) {
        target.nullable = false;
        target.unique = false;
        if (target.default?.kind === 'null') target.default = { kind: 'none' };
    }
}

/** A column the database numbers, or not. The kinds which number one column per table number this one only, and
 * MySQL numbers a key only : the column becomes the key when there is none. */
export function setAutoIncrement(meta: IDesignerMeta, design: ITableDesign, target: IColumnDesign, on: boolean): void {
    target.autoIncrement = on;
    if (!on) return;
    target.nullable = false;
    target.default = { kind: 'none' };
    target.computed = null;
    if (meta.kind !== 'POSTGRE_SQL_DB') {
        for (const other of design.columns) if (other !== target) other.autoIncrement = false;
    }
    const isMysql = meta.kind === 'MYSQL_DB' || meta.kind === 'MARIA_DB';
    if (isMysql && !target.primaryKey && !target.unique && !design.columns.some(each => each.primaryKey)) setPrimaryKey(target, true);
}

/** A copy of a column, named apart : a new column, which was nothing on the server. */
export function duplicateColumn(design: ITableDesign, target: IColumnDesign): IColumnDesign {
    const copy: IColumnDesign = JSON.parse(JSON.stringify(target));
    copy.uid = uid();
    copy.name = uniqueName(`${target.name}_copy`, design.columns.map(each => each.name));
    copy.primaryKey = false;
    copy.autoIncrement = false;
    for (const key of ['originalName', 'uniqueName', 'uniqueKind', 'referredBy']) delete (copy as any)[key];
    return copy;
}

/** A list with the item at `index` moved by `delta` places : the same list when it can not move. */
export function moveItem<T>(list: T[], index: number, delta: number): T[] {
    const to = index + delta;
    if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list;
    const moved = list.slice();
    const [item] = moved.splice(index, 1);
    moved.splice(to, 0, item);
    return moved;
}

/** A column renamed : the indexes, the keys and the time series which name it follow. `from` is the name it had, when
 * it was typed into the column already. */
export function renameColumn(design: ITableDesign, target: IColumnDesign, to: string, from = target.name): void {
    target.name = to;
    if (!from || from === to) return;
    for (const index of design.indexes) for (const part of index.columns) if (part.name === from) part.name = to;
    for (const key of design.foreignKeys) key.columns = key.columns.map(name => (name === from ? to : name));
    for (const key of design.foreignKeys) if (key.refTable === design.name) key.refColumns = key.refColumns.map(name => (name === from ? to : name));
    if (design.options.timeField === from) design.options.timeField = to;
    if (design.options.metaField === from) design.options.metaField = to;
}

/** A column removed : the parts of indexes and keys which named it go with it, and what is left empty goes too. */
export function removeColumn(design: ITableDesign, target: IColumnDesign): void {
    design.columns = design.columns.filter(each => each !== target);
    for (const index of design.indexes) index.columns = index.columns.filter(part => part.name !== target.name);
    design.indexes = design.indexes.filter(index => index.columns.length);
    design.foreignKeys = design.foreignKeys.filter(key => !key.columns.includes(target.name));
}

/** A new index of the columns, unique or not. */
export function newIndex(columns: string[] = [], unique = false): IIndexDesign {
    return {
        uid: uid('i'),
        name: '',
        columns: columns.map(name => ({
            name,
            order: 'ASC' as const,
        })),
        unique,
        method: '',
        where: '',
    };
}

/** A new foreign key of a column to the key of another table. */
export function newForeignKey(column = '', refTable = '', refColumn = ''): IForeignKeyDesign {
    return {
        uid: uid('f'),
        name: '',
        columns: column ? [column] : [],
        refTable,
        refColumns: refColumn ? [refColumn] : [],
        onDelete: 'NO ACTION',
        onUpdate: 'NO ACTION',
    };
}

export function newCheck(expression = ''): ICheckDesign {
    return {
        uid: uid('k'),
        name: '',
        expression,
    };
}

/** The name the server makes for an index without one, for the placeholder of its field (`ix_orders_at`). */
export function suggestedIndexName(meta: IDesignerMeta, design: ITableDesign, index: IIndexDesign): string {
    const parts = [index.unique ? 'uq' : 'ix', design.name || 'table', ...index.columns.map(part => part.name)].filter(Boolean);
    return parts.join('_').replace(/[. ]/g, '_');
}

/** Whether a value is nothing to send : `undefined`, `null`, an empty text or list. */
function isEmpty(value: any): boolean {
    return value === undefined || value === null || value === '' || (Array.isArray(value) && value.length === 0);
}

/** An object without its empty fields and its ids of the page. */
function cleaned(item: any): any {
    const out: any = {};
    for (const [key, value] of Object.entries(item)) {
        if (key === 'uid' || isEmpty(value)) continue;
        out[key] = value;
    }
    return out;
}

/** The design as the server is sent it : without the ids of the page and the empty fields, and without what the kind of
 * database has no field for. */
export function toPayload(meta: IDesignerMeta, design: ITableDesign): any {
    const columns = design.columns.map((each) => {
        const out = cleaned(each);
        if (out.default?.kind === 'none') delete out.default;
        if (out.default && out.default.kind === 'null') delete out.default.value;
        if (out.identity) {
            out.identity = cleaned(out.identity);
            if (!each.autoIncrement || !Object.keys(out.identity).length) delete out.identity;
        }
        if (!out.computed?.expression) delete out.computed;
        if (!out.lengthMax) delete out.lengthMax;
        for (const flag of ['unsigned', 'array', 'primaryKey', 'unique', 'autoIncrement', 'onUpdateCurrentTimestamp']) if (out[flag] === false) delete out[flag];
        return out;
    });
    const options = cleaned(design.options || {});
    for (const flag of ['unlogged', 'capped', 'strict', 'clustered']) if (options[flag] === false) delete options[flag];
    const payload: any = {
        name: (design.name || '').trim(),
        ifNotExists: !!design.ifNotExists,
        columns,
        indexes: design.indexes.map(index => cleaned({
            ...index,
            columns: index.columns.map(part => cleaned(part)),
        })),
        foreignKeys: design.foreignKeys.map(key => cleaned(key)),
        checks: design.checks.map(check => cleaned(check)),
        options,
    };
    if (design.schema && meta.defaultSchema) payload.schema = design.schema.trim();
    if (design.comment?.trim()) payload.comment = design.comment.trim();
    if (design.primaryKeyName?.trim()) payload.primaryKeyName = design.primaryKeyName.trim();
    for (const key of ['originalName', 'originalSchema']) if ((design as any)[key]) payload[key] = (design as any)[key];
    if (design.validatorKept) payload.validatorKept = true;
    return payload;
}

// ── A table there is ───────────────────────────────────────────────────────────────────────────────────────────

/** A design the server read from a table there is, in the form the page edits : every item with an id of the page
 * and the fields a new one has. */
export function fromServer(design: any): ITableDesign {
    const read: ITableDesign = {
        ...design,
        name: design?.name || '',
        ifNotExists: false,
        columns: (design?.columns || []).map((each: any) => ({
            nullable: true,
            default: { kind: 'none' },
            ...each,
            type: each.type ?? '',
            uid: uid(),
        })),
        indexes: (design?.indexes || []).map((each: any) => ({
            unique: false,
            method: '',
            where: '',
            ...each,
            columns: (each.columns || []).map((part: any) => ({
                order: 'ASC',
                ...part,
            })),
            uid: uid('i'),
        })),
        foreignKeys: (design?.foreignKeys || []).map((each: any) => ({
            onDelete: 'NO ACTION',
            onUpdate: 'NO ACTION',
            ...each,
            uid: uid('f'),
        })),
        checks: (design?.checks || []).map((each: any) => ({
            ...each,
            uid: uid('k'),
        })),
        options: { ...(design?.options || {}) },
    };
    return read;
}

/** A column as the server is sent it, without what says which column it was. */
function columnShape(meta: IDesignerMeta, column: IColumnDesign): string {
    const [shaped] = toPayload(meta, {
        name: 't',
        ifNotExists: false,
        columns: [column],
        indexes: [],
        foreignKeys: [],
        checks: [],
        options: {},
    }).columns;
    for (const key of ['name', 'originalName', 'uniqueName', 'uniqueKind', 'referredBy']) delete shaped[key];
    return JSON.stringify(shaped, Object.keys(shaped).sort());
}

/** What became of a column of a table there is : new, its definition changed, only its name, or nothing. */
export function columnState(meta: IDesignerMeta, original: ITableDesign, column: IColumnDesign): 'new' | 'changed' | 'renamed' | null {
    const was = column.originalName ? original.columns.find(each => each.name === column.originalName) : undefined;
    if (!was) return 'new';
    if (columnShape(meta, was) !== columnShape(meta, column)) return 'changed';
    return was.name !== column.name ? 'renamed' : null;
}

/** The columns of a table there is the design does not hold any more. */
export function removedColumns(original: ITableDesign, design: ITableDesign): IColumnDesign[] {
    return original.columns.filter(was => !design.columns.some(each => each.originalName === was.name));
}

/** A column removed put back as it was, where it was. */
export function restoreColumn(original: ITableDesign, design: ITableDesign, name: string): IColumnDesign | undefined {
    const at = original.columns.findIndex(each => each.name === name);
    if (at < 0 || design.columns.some(each => each.originalName === name)) return undefined;
    const back: IColumnDesign = {
        ...JSON.parse(JSON.stringify(original.columns[at])),
        uid: uid(),
    };
    if (design.columns.some(each => each.name.toLowerCase() === back.name.toLowerCase())) back.name = uniqueName(back.name, design.columns.map(each => each.name));
    design.columns.splice(Math.min(at, design.columns.length), 0, back);
    return back;
}

/** Whether a design differs from the one the table was read with. */
export function isChanged(meta: IDesignerMeta, original: ITableDesign, design: ITableDesign): boolean {
    return JSON.stringify(toPayload(meta, original)) !== JSON.stringify(toPayload(meta, design));
}

/** The columns a design renamed : `{ from, to }`, for the schema of the table, which follows. */
export function renamesOf(design: ITableDesign): { from: string; to: string }[] {
    return design.columns.filter(each => each.originalName && each.originalName !== each.name).map(each => ({
        from: each.originalName,
        to: each.name,
    }));
}

/** The design with the columns a schema of API Maker asks for (`columns`, by field) : a column the table has takes
 * the type, the size and whether it can be NULL the schema asks for; a column it has not is added. `fields` names
 * the ones to take, else all. The columns taken. */
export function withAskedColumns(meta: IDesignerMeta, design: ITableDesign, columns: { [field: string]: any }, fields?: string[]): IColumnDesign[] {
    const taken: IColumnDesign[] = [];
    for (const [field, asked] of Object.entries(columns || {})) {
        if (fields && !fields.includes(field)) continue;
        const at = design.columns.findIndex(each => each.name === field);
        if (at < 0) {
            const made = column({
                ...asked,
                uid: uid(),
            });
            design.columns.push(made);
            taken.push(made);
            continue;
        }
        const typed = asked.type && findType(meta, asked.type)?.name !== findType(meta, design.columns[at].type)?.name ? applyType(meta, design.columns[at], asked.type) : { ...design.columns[at] };
        for (const key of ['length', 'lengthMax', 'precision', 'scale']) if (asked[key] !== undefined) (typed as any)[key] = asked[key];
        if (asked.nullable === false && !typed.primaryKey) typed.nullable = false;
        design.columns[at] = typed;
        taken.push(typed);
    }
    return taken;
}

/** A difference of a table and its schema in a few words : `missing in the schema`, `type`. */
export function syncWords(what: TSyncWhat): string {
    const words: { [what in TSyncWhat]: string } = {
        missingInSchema: 'not in the schema',
        missingInTable: 'not in the table',
        type: 'type',
        required: 'required',
        maxLength: 'max length',
        primaryKey: 'primary key',
        autoIncrement: 'auto number',
    };
    return words[what] || what;
}

// ── Issues ─────────────────────────────────────────────────────────────────────────────────────────────────────

/** The issues by the path of the design they are about : `columns[2].length`. */
export function issuesByPath(issues: IDesignIssue[]): { [path: string]: IDesignIssue[] } {
    const byPath: { [path: string]: IDesignIssue[] } = {};
    for (const issue of issues || []) (byPath[issue.path] = byPath[issue.path] || []).push(issue);
    return byPath;
}

/** The issues of a place and of the places inside it : `columns[2]` holds `columns[2].length`. */
export function issuesUnder(issues: IDesignIssue[], path: string): IDesignIssue[] {
    return (issues || []).filter(issue => issue.path === path || issue.path.startsWith(`${path}.`) || issue.path.startsWith(`${path}[`));
}

/** Where an issue is, in words : `Column 'total' › scale`. */
export function issuePlace(design: ITableDesign, path: string): string {
    if (!path) return 'Table';
    const match = /^(columns|indexes|foreignKeys|checks)\[(\d+)\](?:\.(.+))?$/.exec(path);
    if (!match) return path.replace(/^options\./, 'Options › ');
    const [, list, at, rest] = match;
    const index = Number(at);
    const labels: { [list: string]: string } = {
        columns: 'Column',
        indexes: 'Index',
        foreignKeys: 'Foreign key',
        checks: 'Check',
    };
    const named = list === 'columns' ? design.columns[index]?.name : (design as any)[list]?.[index]?.name;
    const what = named ? `${labels[list]} '${named}'` : `${labels[list]} ${index + 1}`;
    return rest ? `${what} › ${rest}` : what;
}

// ── Scripts ────────────────────────────────────────────────────────────────────────────────────────────────────

/** A few words of a statement for a list : `CREATE TABLE orders`, `db.createCollection("users")`. */
export function statementSummary(text: string): string {
    const plain = (text || '').replace(/\s+/g, ' ').trim();
    if (plain.startsWith('db.') || plain.startsWith('{') || plain.startsWith('[')) return plain.length > 80 ? `${plain.slice(0, 77)}…` : plain;
    const words = plain.split(' ');
    const keywords = /^(CREATE|ALTER|DROP|TRUNCATE|INSERT|UPDATE|DELETE|COMMENT|GRANT|REVOKE|RENAME|SELECT|EXEC|EXECUTE|IF|BEGIN|DECLARE|SET|USE|WITH|CALL|MERGE|OR|REPLACE|UNIQUE|INDEX|TABLE|VIEW|SEQUENCE|TRIGGER|PROCEDURE|FUNCTION|SCHEMA|DATABASE|TYPE|PACKAGE|BODY|USER|ROLE|EXTENSION|ON|INTO|FROM|NOT|EXISTS|COLUMN|TEMPORARY|TEMP|UNLOGGED|GLOBAL|CLUSTERED|NONCLUSTERED|BITMAP|MATERIALIZED)$/i;
    const summary: string[] = [];
    for (const word of words) {
        summary.push(word);
        if (!keywords.test(word)) break;
        if (summary.length >= 7) break;
    }
    const made = summary.join(' ').replace(/\($/, '');
    return made.length > 80 ? `${made.slice(0, 77)}…` : made;
}

/**
 * What a change of a table does, in one line : the summary of the change a migration script records.
 * `Create table orders : 4 columns, 1 index`, `Change table orders : add column note, drop column old`.
 */
export function recordedSummary(meta: Pick<IDesignerMeta, 'kind'>, mode: 'create' | 'edit', design: ITableDesign, listed: string, changes: IChange[] = []): string {
    const mongo = meta?.kind === 'MONGO_DB';
    const what = mongo ? 'collection' : 'table';
    const of = (count: number, one: string) => `${count} ${one}${count === 1 ? '' : 's'}`;
    if (mode === 'create') {
        const parts = [of(design?.columns?.length || 0, mongo ? 'field' : 'column')];
        if (design?.indexes?.length) parts.push(of(design.indexes.length, 'index').replace(/indexs$/, 'indexes'));
        if (!mongo && design?.foreignKeys?.length) parts.push(of(design.foreignKeys.length, 'foreign key'));
        return `Create ${what} ${listed} : ${parts.join(', ')}`;
    }
    const words: { [what: string]: string } = {
        table: what,
        column: mongo ? 'field' : 'column',
        primaryKey: 'primary key',
        index: 'index',
        foreignKey: 'foreign key',
        check: 'check',
        option: 'option',
        database: 'database',
    };
    const said = changes.slice(0, 3).map(change => `${change.action} ${words[change.what] || change.what} ${change.name}`.trim());
    const more = changes.length > 3 ? `, and ${changes.length - 3} more` : '';
    return said.length ? `Change ${what} ${listed} : ${said.join(', ')}${more}` : `Change ${what} ${listed}`;
}

/** The statements which remove or empty what is there : a person is asked before they run. */
export function destructiveStatements(texts: string[]): string[] {
    const sql = /^\s*(DROP\s|TRUNCATE\s|ALTER\s+TABLE\s+[^;]*\sDROP\s|DELETE\s+FROM\s+(?![^;]*\sWHERE\s))/i;
    const mongo = /\.(drop|dropDatabase|dropIndex)\s*\(|"(drop|dropDatabase|dropIndexes|delete)"\s*:|\b(drop|dropDatabase|dropIndexes)\s*:/;
    return (texts || []).filter(text => sql.test(text) || mongo.test(text));
}

/** The line of the script an error of a statement is on : the database says where in the statement, each its way. */
export function errorLine(statement: IScriptStatementView): number {
    const error = statement.error;
    const start = statement.line || 1;
    if (!error) return start;
    // PostgreSQL : the character of the statement, from 1.
    const position = Number(error.position);
    if (Number.isFinite(position) && position > 0) return start + (statement.text.slice(0, position - 1).match(/\n/g) || []).length;
    // MySQL and MariaDB : "... near 'x' at line 3".
    const atLine = /at line (\d+)/.exec(error.message || '');
    if (atLine) return start + Number(atLine[1]) - 1;
    return start;
}

/** The details of an error which say more than its message : the hint and the detail of PostgreSQL, the code of MySQL
 * and MongoDB. */
export function errorDetails(error: { [key: string]: any } | undefined): { label: string; value: string }[] {
    if (!error) return [];
    const shown: [string, string][] = [
        ['detail', 'Detail'], ['hint', 'Hint'], ['where', 'Where'], ['code', 'Code'], ['sqlState', 'SQL state'],
        ['errno', 'Error'], ['codeName', 'Code name'], ['constraint', 'Constraint'], ['table', 'Table'], ['column', 'Column'],
    ];
    const details: { label: string; value: string }[] = [];
    for (const [key, label] of shown) {
        const value = error[key];
        if (value !== undefined && value !== null && value !== '' && typeof value !== 'object') {
            details.push({
                label,
                value: String(value),
            });
        }
    }
    return details;
}

/** A duration for a person : `840 µs`, `12 ms`, `3.4 s`, `2 min 5 s`. */
export function formatMillis(millis: number): string {
    if (!Number.isFinite(millis) || millis < 0) return '—';
    if (millis < 1) return `${Math.round(millis * 1000)} µs`;
    if (millis < 1000) return `${Math.round(millis * 10) / 10} ms`;
    if (millis < 60000) return `${Math.round(millis / 100) / 10} s`;
    const minutes = Math.floor(millis / 60000);
    return `${minutes} min ${Math.round((millis % 60000) / 1000)} s`;
}

/** The sentence of a report : `3 statements ran in 42 ms`, `1 of 3 failed`, `rolled back`. */
export function reportSentence(report: IScriptReport): string {
    const total = report.statements.length;
    const took = formatMillis(report.millis);
    const statements = (count: number) => `${count} statement${count === 1 ? '' : 's'}`;
    if (report.transaction === 'rolledBack') return `${report.failed} of ${statements(total)} failed : the transaction was rolled back, nothing changed (${took}).`;
    if (!report.failed) return `${statements(report.done)} ran in ${took}${report.transaction === 'committed' ? ', committed' : ''}.`;
    const skipped = report.skipped ? `, ${report.skipped} not run` : '';
    return `${report.failed} of ${statements(total)} failed${skipped} (${took}).`;
}

/** The columns of the rows a statement gave, in the order they first come. */
export function rowColumns(rows: any[]): string[] {
    const names: string[] = [];
    for (const row of rows || []) {
        if (!row || typeof row !== 'object') continue;
        for (const name of Object.keys(row)) if (!names.includes(name)) names.push(name);
    }
    return names;
}

/** A value of a row for a cell : objects as JSON, texts as they are. */
export function cellText(value: any): string {
    if (value === null || value === undefined) return 'NULL';
    if (typeof value === 'object') {
        if (value.$date) return String(value.$date.$numberLong ? new Date(Number(value.$date.$numberLong)).toISOString() : value.$date);
        if (value.$oid) return String(value.$oid);
        return JSON.stringify(value);
    }
    return String(value);
}

// ── Drafts ─────────────────────────────────────────────────────────────────────────────────────────────────────

export interface IDraft {
    version: 1;
    savedAt: number;
    design?: ITableDesign;
    script?: string;
}

/** The key a draft of a database is kept under in the browser. */
export function draftKey(instanceName: string, database: string): string {
    return `am-table-designer:${instanceName}:${database}`;
}

/** A draft as it is kept. */
export function serializeDraft(design: ITableDesign | undefined, script: string | undefined, now: number): string {
    const draft: IDraft = {
        version: 1,
        savedAt: now,
    };
    if (design) draft.design = design;
    if (script) draft.script = script;
    return JSON.stringify(draft);
}

/** A kept draft, when it is one, younger than `maxAgeMillis` and not empty. */
export function parseDraft(text: string | null, now: number, maxAgeMillis = 7 * 24 * 3600 * 1000): IDraft | null {
    if (!text) return null;
    try {
        const draft = JSON.parse(text);
        if (!draft || draft.version !== 1 || typeof draft.savedAt !== 'number' || now - draft.savedAt > maxAgeMillis) return null;
        const design: ITableDesign | undefined = draft.design && Array.isArray(draft.design.columns) ? draft.design : undefined;
        const script = typeof draft.script === 'string' && draft.script.trim() ? draft.script : undefined;
        if (!design && !script) return null;
        if (design) {
            for (const list of ['indexes', 'foreignKeys', 'checks']) if (!Array.isArray((design as any)[list])) (design as any)[list] = [];
            design.options = design.options || {};
            for (const each of design.columns) each.uid = each.uid || uid();
        }
        return {
            version: 1,
            savedAt: draft.savedAt,
            design,
            script,
        };
    } catch (_e) {
        return null;
    }
}

/** Whether a design holds more than what a new one starts with : worth keeping as a draft. */
export function isWorthKeeping(meta: IDesignerMeta, design: ITableDesign): boolean {
    const fresh = newDesign(meta);
    const strip = (value: ITableDesign) => JSON.stringify({
        ...toPayload(meta, value),
        columns: value.columns.map(each => ({
            ...each,
            uid: '',
        })),
    });
    return !!design.name || strip(design) !== strip(fresh);
}
