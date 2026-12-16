/* eslint-disable */
// The table designer without Angular (src/app/modules/api-info/db-cell/table-designer/table-designer-model.ts) : what a
// new table starts with, the columns a person adds with one click, what a type takes when it is chosen, the design as
// the server is sent it, and how what the server answers is shown.
//
//   node --test tests/
//
// `meta.json` is what the server tells the designer about each kind of database (`am_ddl::meta`), written by
// the server : `AM_DDL_META_JSON=<this folder>/meta.json cargo test -p am-ddl meta::`. The presets are checked
// against the real lists of types. With `AM_DDL_PAYLOADS=<file>`, the designs made here are written to that file, and
// `cargo test -p am-ddl` with the same variable checks that the server finds no error in them.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const SOURCE = path.join(__dirname, '../../src/app/modules/api-info/db-cell/table-designer/table-designer-model.ts');
const META = require('./meta.json');
const KINDS = Object.keys(META);

function load() {
    const { outputText } = ts.transpileModule(fs.readFileSync(SOURCE, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, require);
    return module.exports;
}

const model = load();

/** The designs made by these tests, by kind, for the check of the server. */
const MADE = Object.fromEntries(KINDS.map(kind => [kind, []]));
const keep = (kind, design) => MADE[kind].push(model.toPayload(META[kind], design));

/** Tables read back from real servers of each kind (MySQL 26.7, MariaDB 13.0, PostgreSQL 18, MongoDB 8.3) as the server
 * gives them to the panel (`describe`) : written by the live tests of
 * the server with `AM_DDL_READ_BACK=<folder>`, the fewest which hold every field the server gives. */
const READ_BACK = require('./read-back.json');

test('the server tells the designer about the four kinds of database', () => {
    assert.deepEqual(KINDS.sort(), ['MARIA_DB', 'MONGO_DB', 'MYSQL_DB', 'POSTGRE_SQL_DB']);
    for (const kind of KINDS) {
        const meta = META[kind];
        assert.ok(meta.types.length >= 15, kind);
        assert.ok(meta.example.length > 100, kind);
        assert.equal(meta.sql, kind !== 'MONGO_DB');
    }
});

test('a type is found by its name or an alias, whatever its letters', () => {
    const pg = META.POSTGRE_SQL_DB;
    assert.equal(model.findType(pg, 'VARCHAR').name, 'character varying');
    assert.equal(model.findType(pg, ' timestamptz ').name, 'timestamp with time zone');
    assert.equal(model.findType(pg, 'Double   Precision').name, 'double precision');
    assert.equal(model.findType(pg, 'citext'), undefined);
    assert.equal(model.findType(pg, ''), undefined);
    assert.equal(model.findType(META.MYSQL_DB, 'integer').name, 'INT');
});

test('a new table starts with a key the database numbers, and the options its database likes', () => {
    for (const kind of KINDS) {
        const meta = META[kind];
        const design = model.newDesign(meta, 'orders');
        assert.equal(design.name, 'orders');
        if (kind === 'MONGO_DB') {
            assert.equal(design.columns.length, 0, 'a collection checks no field until it is given one');
            assert.equal(design.ifNotExists, false);
        } else {
            assert.equal(design.columns.length, 1, kind);
            const id = design.columns[0];
            assert.ok(id.primaryKey && id.autoIncrement && !id.nullable, kind);
            assert.ok(model.findType(meta, id.type)?.autoIncrement, `${kind} numbers ${id.type}`);
        }
        assert.equal(design.schema, meta.defaultSchema || undefined);
        keep(kind, design);
    }
    assert.deepEqual(model.newDesign(META.MYSQL_DB).options, { engine: 'InnoDB', charset: 'utf8mb4' });
    assert.equal(model.newDesign(META.POSTGRE_SQL_DB).ifNotExists, true);
});

test('every preset makes columns of types of its database, named once', () => {
    for (const kind of KINDS) {
        const meta = META[kind];
        const design = model.newDesign(meta, 'items');
        for (const preset of model.COLUMN_PRESETS) {
            const made = model.presetColumns(meta, design, preset.key);
            assert.ok(made.length >= 1, `${kind} ${preset.key}`);
            for (const column of made) {
                assert.ok(model.findType(meta, column.type), `${kind} ${preset.key} : ${column.type} is a type of the list`);
                assert.ok(column.uid && column.name, `${kind} ${preset.key}`);
            }
            design.columns.push(...made);
        }
        const names = design.columns.map(column => column.name.toLowerCase());
        assert.equal(new Set(names).size, names.length, `${kind} : ${names}`);
        assert.equal(design.columns.filter(column => column.primaryKey).length, kind === 'MONGO_DB' ? 0 : 1, `${kind} has one key`);
        keep(kind, design);
    }
    assert.deepEqual(model.presetColumns(META.MYSQL_DB, model.newDesign(META.MYSQL_DB), 'nothing'), []);
    const stamps = model.presetColumns(META.MYSQL_DB, model.newDesign(META.MYSQL_DB), 'timestamps');
    assert.deepEqual(stamps.map(column => column.name), ['created_at', 'updated_at']);
    assert.equal(stamps[1].onUpdateCurrentTimestamp, true);
    const uuid = model.presetColumns(META.POSTGRE_SQL_DB, { ...model.newDesign(META.POSTGRE_SQL_DB), columns: [] }, 'uuid');
    assert.deepEqual([uuid[0].type, uuid[0].primaryKey, uuid[0].default.value], ['uuid', true, 'gen_random_uuid()']);
});

test('a new column is a text of 255 characters with a name of its own', () => {
    const meta = META.POSTGRE_SQL_DB;
    const design = model.newDesign(meta);
    const first = model.newColumn(meta, design);
    design.columns.push(first);
    const second = model.newColumn(meta, design);
    assert.deepEqual([first.name, first.type, first.length], ['column', 'character varying', 255]);
    assert.equal(second.name, 'column_2');
    assert.equal(model.newColumn(META.MYSQL_DB, model.newDesign(META.MYSQL_DB)).type, 'VARCHAR');
    assert.equal(model.newColumn(META.MONGO_DB, model.newDesign(META.MONGO_DB)).type, 'string');
    assert.equal(model.uniqueName('a', ['A', 'a_2']), 'a_3');
    assert.equal(model.uniqueName('b', ['a']), 'b');
});

test('a type chosen for a column brings its parameters and takes away what it can not be', () => {
    const mysql = META.MYSQL_DB;
    let column = { uid: 'x', name: 'n', type: 'INT', unsigned: true, autoIncrement: true, nullable: false, collation: 'utf8mb4_bin' };
    column = model.applyType(mysql, column, 'varchar');
    assert.deepEqual([column.type, column.length, column.unsigned, column.autoIncrement], ['VARCHAR', 255, false, false]);
    column.collation = 'utf8mb4_bin';
    column = model.applyType(mysql, column, 'DECIMAL');
    assert.deepEqual([column.precision, column.scale, column.length, column.collation], [10, 0, null, '']);
    column = model.applyType(mysql, column, 'ENUM');
    column.values = ['a', 'b'];
    column = model.applyType(mysql, column, 'SET');
    assert.deepEqual(column.values, ['a', 'b'], 'the values stay for another type of values');
    column = model.applyType(mysql, column, 'TEXT');
    assert.deepEqual(column.values, []);
    column = model.applyType(mysql, column, 'VECTOR');
    assert.equal(column.precision, 1, 'a VECTOR needs its dimensions');
    column = model.applyType(mysql, column, 'something');
    assert.equal(column.type, 'something', 'a type of no list is kept as it is typed');
    // A serial numbers itself : no default, no numbering asked, never NULL.
    let serial = { uid: 'y', name: 's', type: 'integer', nullable: true, autoIncrement: true, default: { kind: 'value', value: '1' } };
    serial = model.applyType(META.POSTGRE_SQL_DB, serial, 'bigserial');
    assert.deepEqual([serial.autoIncrement, serial.default.kind, serial.nullable], [false, 'none', false]);
    // The limits of a field of MongoDB go with a type which does not take them.
    const field = model.applyType(META.MONGO_DB, { uid: 'm', name: 'f', type: 'string', nullable: true, pattern: '^a', minimum: 1, items: 'string' }, 'int');
    assert.deepEqual([field.pattern, field.minimum, field.items], ['', 1, '']);
});

test('the grid shows a type with its parameters', () => {
    const label = (kind, column) => model.typeLabel(META[kind], { uid: 'x', name: 'n', nullable: true, ...column });
    assert.equal(label('MYSQL_DB', { type: 'VARCHAR', length: 255 }), 'VARCHAR(255)');
    assert.equal(label('MYSQL_DB', { type: 'INT', unsigned: true }), 'INT UNSIGNED');
    assert.equal(label('MYSQL_DB', { type: 'ENUM', values: ['a', 'b', 'c'] }), 'ENUM(3)');
    assert.equal(label('POSTGRE_SQL_DB', { type: 'numeric', precision: 12, scale: 2 }), 'numeric(12, 2)');
    assert.equal(label('POSTGRE_SQL_DB', { type: 'integer', array: true }), 'integer[]');
    assert.equal(label('POSTGRE_SQL_DB', { type: 'character varying', length: 20 }), 'character varying(20)');
    assert.equal(label('POSTGRE_SQL_DB', { type: 'citext' }), 'citext');
    assert.equal(label('POSTGRE_SQL_DB', { type: '' }), '—');
});

test('a key can not be NULL, and a table numbers the columns its database lets it', () => {
    const mysql = META.MYSQL_DB;
    const design = { ...model.newDesign(mysql), columns: [] };
    const a = { uid: 'a', name: 'a', type: 'INT', nullable: true, default: { kind: 'null' } };
    const b = { uid: 'b', name: 'b', type: 'INT', nullable: true };
    design.columns.push(a, b);
    model.setPrimaryKey(a, true);
    assert.deepEqual([a.primaryKey, a.nullable, a.default.kind], [true, false, 'none']);
    model.setPrimaryKey(a, false);
    model.setAutoIncrement(mysql, design, b, true);
    assert.ok(b.autoIncrement && b.primaryKey, 'MySQL numbers a key : the column becomes the key');
    model.setAutoIncrement(mysql, design, a, true);
    assert.deepEqual([a.autoIncrement, b.autoIncrement], [true, false], 'one numbered column per table');
    // PostgreSQL numbers as many columns as it likes.
    const pg = META.POSTGRE_SQL_DB;
    const many = { ...model.newDesign(pg), columns: [] };
    const x = { uid: 'x', name: 'x', type: 'bigint', nullable: true };
    const y = { uid: 'y', name: 'y', type: 'bigint', nullable: true };
    many.columns.push(x, y);
    model.setAutoIncrement(pg, many, x, true);
    model.setAutoIncrement(pg, many, y, true);
    assert.deepEqual([x.autoIncrement, y.autoIncrement, x.primaryKey], [true, true, undefined]);
    model.setAutoIncrement(pg, many, y, false);
    assert.equal(y.autoIncrement, false);
});

test('columns move, are copied, renamed and removed with what names them', () => {
    const meta = META.POSTGRE_SQL_DB;
    const design = model.newDesign(meta, 'orders');
    const [id] = design.columns;
    const at = { uid: 'at', name: 'at', type: 'timestamp', nullable: true };
    const parent = { uid: 'p', name: 'parent_id', type: 'bigint', nullable: true };
    design.columns.push(at, parent);
    design.indexes.push(model.newIndex(['at', 'parent_id']), model.newIndex(['at']));
    design.foreignKeys.push(model.newForeignKey('parent_id', 'orders', 'id'));
    design.options.timeField = 'at';
    assert.deepEqual(model.moveItem(design.columns, 2, -1).map(each => each.name), ['id', 'parent_id', 'at']);
    assert.equal(model.moveItem(design.columns, 0, -1), design.columns, 'the first stays first');
    const copy = model.duplicateColumn(design, id);
    assert.deepEqual([copy.name, copy.primaryKey, copy.autoIncrement, copy.uid !== id.uid], ['id_copy', false, false, true]);
    model.renameColumn(design, id, 'key');
    assert.equal(id.name, 'key');
    assert.deepEqual(design.foreignKeys[0].refColumns, ['key'], 'a key to the table itself follows its column');
    at.name = 'made_at';
    model.renameColumn(design, at, 'made_at', 'at');
    assert.deepEqual(design.indexes.map(index => index.columns.map(part => part.name)), [['made_at', 'parent_id'], ['made_at']]);
    assert.equal(design.options.timeField, 'made_at');
    model.removeColumn(design, at);
    assert.deepEqual(design.indexes.map(index => index.columns.map(part => part.name)), [['parent_id']], 'an index left empty goes');
    model.removeColumn(design, parent);
    assert.deepEqual([design.indexes.length, design.foreignKeys.length], [0, 0]);
    assert.equal(model.suggestedIndexName(meta, { name: 'orders' }, model.newIndex(['a', 'b'], true)), 'uq_orders_a_b');
});

test('the design is sent without the ids of the page and its empty fields', () => {
    const meta = META.POSTGRE_SQL_DB;
    const design = model.newDesign(meta, ' orders ');
    design.comment = '  ';
    design.columns.push(
        { uid: 'n', name: 'name', type: 'character varying', length: 100, nullable: false, unique: false, default: { kind: 'value', value: 'x' }, comment: '', identity: { start: null } },
        { uid: 't', name: 'twice', type: 'integer', nullable: true, computed: { expression: 'id * 2', stored: true }, default: { kind: 'none' } },
        { uid: 'e', name: 'empty', type: 'integer', nullable: true, computed: { expression: '', stored: false }, default: { kind: 'null', value: 'ignored' } },
    );
    design.indexes.push({ ...model.newIndex(['name']), name: '' });
    const payload = model.toPayload(meta, design);
    assert.equal(payload.name, 'orders');
    assert.equal(payload.schema, 'public');
    assert.equal(payload.comment, undefined);
    assert.equal(JSON.stringify(payload).includes('"uid"'), false);
    assert.deepEqual(payload.columns[1], { name: 'name', type: 'character varying', length: 100, nullable: false, default: { kind: 'value', value: 'x' } });
    assert.deepEqual(payload.columns[2], { name: 'twice', type: 'integer', nullable: true, computed: { expression: 'id * 2', stored: true } });
    assert.deepEqual(payload.columns[3], { name: 'empty', type: 'integer', nullable: true, default: { kind: 'null' } });
    assert.deepEqual(payload.indexes, [{ columns: [{ name: 'name', order: 'ASC' }], unique: false }]);
    assert.equal(payload.columns[0].identity, undefined, 'an identity without numbers says nothing');
    assert.equal(model.toPayload(META.MYSQL_DB, design).schema, undefined, 'MySQL has no schemas');
    keep('POSTGRE_SQL_DB', design);
});

test('issues are found by their place, and their place is said in words', () => {
    const issues = [
        { level: 'error', path: 'columns[1].length', message: 'VARCHAR needs a length.' },
        { level: 'warning', path: 'columns[1].type', message: '…' },
        { level: 'error', path: 'columns[10].name', message: '…' },
        { level: 'error', path: 'name', message: '…' },
    ];
    const byPath = model.issuesByPath(issues);
    assert.equal(byPath['columns[1].length'].length, 1);
    assert.deepEqual(model.issuesUnder(issues, 'columns[1]').map(issue => issue.path), ['columns[1].length', 'columns[1].type']);
    const design = { name: 't', columns: [{ name: 'id' }, { name: 'total' }], indexes: [{ name: 'ix' }], foreignKeys: [], checks: [] };
    assert.equal(model.issuePlace(design, 'columns[1].scale'), "Column 'total' › scale");
    assert.equal(model.issuePlace(design, 'indexes[0]'), "Index 'ix'");
    assert.equal(model.issuePlace(design, 'checks[2].expression'), 'Check 3 › expression');
    assert.equal(model.issuePlace(design, 'options.size'), 'Options › size');
    assert.equal(model.issuePlace(design, ''), 'Table');
});

test('a statement is summed up in a few words', () => {
    assert.equal(model.statementSummary('CREATE TABLE IF NOT EXISTS `orders` (\n  id INT\n)'), 'CREATE TABLE IF NOT EXISTS `orders`');
    assert.equal(model.statementSummary('create unique index ix_a on t (a)'), 'create unique index ix_a');
    assert.equal(model.statementSummary('COMMENT ON TABLE public.orders IS \'x\''), 'COMMENT ON TABLE public.orders');
    assert.equal(model.statementSummary('db.createCollection("users", {})'), 'db.createCollection("users", {})');
    assert.equal(model.statementSummary('SELECT 1').length, 'SELECT 1'.length);
    assert.ok(model.statementSummary('db.x.insertOne(' + 'a'.repeat(200) + ')').endsWith('…'));
});

test('what removes or empties is asked about before it runs', () => {
    const found = model.destructiveStatements([
        'CREATE TABLE a (x int)',
        'DROP TABLE a',
        'truncate table b',
        'ALTER TABLE c DROP COLUMN x',
        'ALTER TABLE c ADD y int',
        'DELETE FROM d',
        'DELETE FROM d WHERE id = 1',
        'db.users.drop()',
        'db.dropDatabase()',
        '{ "drop": "users" }',
        'db.users.createIndex({ a: 1 })',
        'UPDATE t SET dropped = 1',
    ]);
    assert.deepEqual(found, ['DROP TABLE a', 'truncate table b', 'ALTER TABLE c DROP COLUMN x', 'DELETE FROM d', 'db.users.drop()', 'db.dropDatabase()', '{ "drop": "users" }']);
});

test('an error is shown at the line of the script it is on', () => {
    const statement = (error, text = 'CREATE TABLE t (\n  a int,\n  b nope\n)') => ({ line: 10, text, truncated: false, error });
    assert.equal(model.errorLine(statement({ message: 'type "nope" does not exist', position: '30' })), 12, 'PostgreSQL : a character');
    assert.equal(model.errorLine(statement({ message: "You have an error near 'nope)' at line 3" })), 12, 'MySQL : at line');
    assert.equal(model.errorLine(statement({ message: 'x' })), 10);
    assert.equal(model.errorLine(statement(undefined)), 10);
    assert.deepEqual(model.errorDetails({ message: 'm', hint: 'Try this.', code: '42704', position: '30', nested: { a: 1 } }), [
        { label: 'Hint', value: 'Try this.' },
        { label: 'Code', value: '42704' },
    ]);
    assert.deepEqual(model.errorDetails(undefined), []);
});

test('a report is said in a sentence, with times a person reads', () => {
    const report = (fields) => ({ statements: [{}, {}, {}], done: 3, failed: 0, rolledBack: 0, skipped: 0, millis: 42.4, transaction: null, ...fields });
    assert.equal(model.reportSentence(report({})), '3 statements ran in 42.4 ms.');
    assert.equal(model.reportSentence(report({ done: 1, transaction: 'committed', statements: [{}] })), '1 statement ran in 42.4 ms, committed.');
    assert.equal(model.reportSentence(report({ done: 1, failed: 1, skipped: 1 })), '1 of 3 statements failed, 1 not run (42.4 ms).');
    assert.equal(model.reportSentence(report({ done: 0, failed: 1, rolledBack: 1, skipped: 1, transaction: 'rolledBack' })), '1 of 3 statements failed : the transaction was rolled back, nothing changed (42.4 ms).');
    assert.equal(model.formatMillis(0.25), '250 µs');
    assert.equal(model.formatMillis(1500), '1.5 s');
    assert.equal(model.formatMillis(125000), '2 min 5 s');
    assert.equal(model.formatMillis(-1), '—');
    assert.deepEqual(model.rowColumns([{ a: 1 }, { b: 2, a: 3 }, null]), ['a', 'b']);
    assert.equal(model.cellText(null), 'NULL');
    assert.equal(model.cellText({ x: [1] }), '{"x":[1]}');
    assert.equal(model.cellText({ $oid: '65a0' }), '65a0');
    assert.equal(model.cellText({ $date: { $numberLong: '0' } }), '1970-01-01T00:00:00.000Z');
});

test('a draft is kept, read back, and forgotten when it is old or empty', () => {
    const meta = META.MYSQL_DB;
    const design = model.newDesign(meta, 'orders');
    const text = model.serializeDraft(design, 'SELECT 1;', 1000);
    const read = model.parseDraft(text, 2000);
    assert.equal(read.design.name, 'orders');
    assert.equal(read.script, 'SELECT 1;');
    assert.equal(model.parseDraft(text, 1000 + 8 * 24 * 3600 * 1000), null, 'a week old');
    assert.equal(model.parseDraft('{nope', 0), null);
    assert.equal(model.parseDraft(null, 0), null);
    assert.equal(model.parseDraft(model.serializeDraft(undefined, '  ', 0), 0), null);
    const partial = model.parseDraft(JSON.stringify({ version: 1, savedAt: 0, design: { name: 'x', columns: [{ name: 'a' }] } }), 0);
    assert.deepEqual([partial.design.indexes, partial.design.options], [[], {}], 'what an old draft lacks is filled in');
    assert.ok(partial.design.columns[0].uid);
    assert.equal(model.draftKey('mysql', 'shop'), 'am-table-designer:mysql:shop');
    assert.equal(model.isWorthKeeping(meta, model.newDesign(meta)), false);
    assert.equal(model.isWorthKeeping(meta, design), true);
    const changed = model.newDesign(meta);
    changed.columns.push(model.newColumn(meta, changed));
    assert.equal(model.isWorthKeeping(meta, changed), true);
});

/** A design as the server reads a table there is (`am_ddl::existing`) : every item says the name it has there. */
function described() {
    return {
        name: 'orders', originalName: 'orders', ifNotExists: false,
        columns: [
            { name: 'id', type: 'BIGINT', unsigned: true, primaryKey: true, autoIncrement: true, nullable: false, default: { kind: 'none' }, originalName: 'id' },
            { name: 'email', type: 'VARCHAR', length: 100, nullable: false, unique: true, uniqueName: 'email', uniqueKind: 'index', default: { kind: 'none' }, originalName: 'email' },
            { name: 'note', type: 'TEXT', nullable: true, default: { kind: 'none' }, originalName: 'note' },
        ],
        indexes: [{ name: 'ix_note', columns: [{ name: 'note', length: 20 }], unique: false, originalName: 'ix_note' }],
        foreignKeys: [],
        checks: [{ name: 'ck_1', expression: 'id > 0', originalName: 'ck_1' }],
        options: { engine: 'InnoDB' },
    };
}

test('a table there is opens as a design whose items say what they were', () => {
    const meta = META.MYSQL_DB;
    const original = model.fromServer(described());
    assert.ok(original.columns.every(column => column.uid) && original.indexes[0].uid && original.checks[0].uid);
    assert.equal(original.indexes[0].columns[0].order, 'ASC', 'what the server leaves out is filled in');
    const design = model.fromServer(described());
    assert.equal(model.isChanged(meta, original, design), false);
    assert.deepEqual(design.columns.map(column => model.columnState(meta, original, column)), [null, null, null]);
    const payload = model.toPayload(meta, design);
    assert.equal(payload.originalName, 'orders');
    assert.equal(payload.columns[1].uniqueName, 'email', 'what the server needs to know of a column is sent back');
    assert.equal(payload.indexes[0].originalName, 'ix_note');

    model.renameColumn(design, design.columns[2], 'remark');
    design.columns[1].length = 255;
    design.columns.push(model.newColumn(meta, design));
    assert.deepEqual(design.columns.map(column => model.columnState(meta, original, column)), [null, 'changed', 'renamed', 'new']);
    assert.equal(design.indexes[0].columns[0].name, 'remark', 'the index follows the rename');
    assert.deepEqual(model.renamesOf(design), [{ from: 'note', to: 'remark' }]);
    assert.equal(model.isChanged(meta, original, design), true);

    model.removeColumn(design, design.columns[0]);
    assert.deepEqual(model.removedColumns(original, design).map(column => column.name), ['id']);
    const back = model.restoreColumn(original, design, 'id');
    assert.equal(design.columns[0], back, 'it goes back where it was');
    assert.equal(model.columnState(meta, original, back), null);
    assert.deepEqual(model.removedColumns(original, design), []);
    assert.equal(model.restoreColumn(original, design, 'id'), undefined, 'it is there once');

    design.columns[1].referredBy = [{ table: 'payments', name: 'fk_payments_order' }];
    const copy = model.duplicateColumn(design, design.columns[1]);
    assert.equal(copy.originalName, undefined, 'a copy is a new column');
    assert.equal(copy.uniqueName, undefined);
    assert.equal(copy.referredBy, undefined, 'no other table refers to a copy');
    assert.equal(model.columnState(meta, original, copy), 'new');
});

/** A table there is whose indexes have the names of its constraints, as the server reads it back : MySQL and MariaDB
 * give the index they make for a key the name of the key (and MariaDB names a check of a column, and an index without
 * a name, after the column); PostgreSQL keeps the names of indexes apart from the ones of constraints, a unique
 * constraint (`constraint`) aside. */
function namedAsConstraints(kind) {
    const was = item => ({ ...item, originalName: item.name });
    const parts = (...names) => names.map(name => ({ name, order: 'ASC' }));
    if (kind === 'MYSQL_DB' || kind === 'MARIA_DB') {
        return {
            name: 'orders', originalName: 'orders', ifNotExists: false,
            columns: [
                { name: 'id', type: 'BIGINT', unsigned: true, primaryKey: true, autoIncrement: true, nullable: false, default: { kind: 'none' } },
                { name: 'customer_id', type: 'BIGINT', unsigned: true, nullable: false, default: { kind: 'none' } },
                { name: 'status', type: 'VARCHAR', length: 10, nullable: false, default: { kind: 'none' } },
            ].map(was),
            indexes: [
                { name: 'fk_orders_customer_id', columns: parts('customer_id'), unique: false },
                { name: 'status', columns: parts('status'), unique: false },
            ].map(was),
            foreignKeys: [was({ name: 'fk_orders_customer_id', columns: ['customer_id'], refTable: 'customers', refColumns: ['id'], onDelete: 'CASCADE', onUpdate: 'NO ACTION' })],
            checks: [was({ name: 'status', expression: "`status` in ('new','paid')" })],
            options: { engine: 'InnoDB' },
        };
    }
    const column = (name, type, more) => was({ name, type, default: { kind: 'none' }, ...more });
    const index = (name, unique, ...columns) => was({ name, columns: parts(...columns), unique });
    const key = (name, column, refTable) => was({ name, columns: [column], refTable, refColumns: ['id'], onDelete: 'NO ACTION', onUpdate: 'NO ACTION' });
    return {
        name: 'orders', originalName: 'orders', ifNotExists: false, primaryKeyName: 'pk_orders',
        columns: [
            column('id', 'bigint', { primaryKey: true, nullable: false }),
            column('customer_id', 'bigint', { nullable: false }),
            column('parent_id', 'bigint', { nullable: true }),
            column('total', 'integer', { nullable: false }),
        ],
        indexes: [
            index('ck_orders_total', false, 'total'),
            index('fk_orders_customer_id', false, 'customer_id'),
            index('fk_orders_parent_id', true, 'parent_id', 'total'),
            { ...index('uq_orders_customer_id_total', true, 'customer_id', 'total'), constraint: true },
        ],
        foreignKeys: [key('fk_orders_customer_id', 'customer_id', 'customers'), key('fk_orders_parent_id', 'parent_id', 'orders')],
        checks: [was({ name: 'ck_orders_total', expression: 'total >= 0' })],
        options: {},
    };
}

test('a table whose indexes have the names of its constraints goes back to the server as it came', () => {
    for (const kind of ['MYSQL_DB', 'MARIA_DB', 'POSTGRE_SQL_DB']) {
        const meta = META[kind];
        const original = model.fromServer(namedAsConstraints(kind));
        const design = model.fromServer(namedAsConstraints(kind));
        assert.equal(model.isChanged(meta, original, design), false, kind);
        const payload = model.toPayload(meta, design);
        const names = list => payload[list].map(item => item.name);
        const sent = namedAsConstraints(kind);
        assert.deepEqual(names('indexes'), sent.indexes.map(index => index.name), kind);
        assert.deepEqual(names('foreignKeys'), sent.foreignKeys.map(key => key.name), kind);
        assert.deepEqual(names('checks'), sent.checks.map(check => check.name), kind);
        assert.ok(payload.indexes.every(index => index.originalName === index.name), kind);
        // The server keeps the name of a unique constraint with the names of the keys and checks : it is told which.
        assert.deepEqual(payload.indexes.map(index => !!index.constraint), sent.indexes.map(index => !!index.constraint), kind);
        // `cargo test -p am-ddl` finds no error in it (AM_DDL_PAYLOADS) : no name is given twice in a list of the server.
        keep(kind, design);
    }
});

test('a design takes the columns a schema asks for', () => {
    const meta = META.POSTGRE_SQL_DB;
    const design = model.fromServer({
        name: 'orders',
        columns: [
            { name: 'id', type: 'bigint', primaryKey: true, nullable: false, originalName: 'id' },
            { name: 'code', type: 'character varying', length: 20, nullable: true, originalName: 'code' },
        ],
    });
    const taken = model.withAskedColumns(meta, design, {
        code: { name: 'code', type: 'character varying', length: 80, nullable: false },
        paid: { name: 'paid', type: 'boolean', nullable: true },
        ignored: { name: 'ignored', type: 'text', nullable: true },
    }, ['code', 'paid']);
    assert.deepEqual(taken.map(column => column.name), ['code', 'paid']);
    assert.equal(design.columns[1].length, 80);
    assert.equal(design.columns[1].nullable, false);
    assert.equal(design.columns[1].originalName, 'code', 'a column there is stays the one it was');
    assert.equal(design.columns[2].name, 'paid');
    assert.ok(design.columns[2].uid);
    assert.equal(model.columnState(meta, model.fromServer({ name: 'orders', columns: [] }), design.columns[2]), 'new');
    assert.equal(model.syncWords('missingInSchema'), 'not in the schema');
});

test.after(() => {
    const target = process.env.AM_DDL_PAYLOADS;
    if (target) fs.writeFileSync(target, JSON.stringify(MADE, null, 2));
});

test('a table read back from a server goes back to the server as it is, with what says which items it had', () => {
    const roundTrips = [];
    for (const [kind, designs] of Object.entries(READ_BACK)) {
        const meta = META[kind];
        assert.ok(designs.length >= 2, kind);
        for (const read of designs) {
            const original = model.fromServer(read);
            const design = model.fromServer(read);
            assert.equal(model.isChanged(meta, original, design), false, `${kind} ${read.name}`);
            assert.ok(design.columns.every(column => model.columnState(meta, original, column) === null), `${kind} ${read.name}`);
            const payload = model.toPayload(meta, original);
            // What the server needs to know of what each item was comes back with it.
            assert.equal(payload.originalName, read.originalName, kind);
            read.columns.forEach((column, at) => {
                for (const key of ['originalName', 'uniqueName', 'uniqueKind', 'defaultName', 'heldBy', 'referredBy', 'identity', 'computed']) {
                    assert.deepEqual(payload.columns[at][key], column[key], `${kind} ${read.name}.${column.name}.${key}`);
                }
            });
            for (const list of ['indexes', 'foreignKeys', 'checks']) {
                (read[list] || []).forEach((item, at) => assert.equal(payload[list][at].originalName, item.originalName, `${kind} ${list}[${at}]`));
            }
            (read.indexes || []).forEach((index, at) => assert.equal(!!payload.indexes[at].constraint, !!index.constraint, `${kind} ${index.name}`));
            roundTrips.push({ kind, read, payload });
        }
    }
    assert.deepEqual(Object.keys(READ_BACK).sort(), KINDS.slice().sort());
    // `cargo test -p am-ddl` with the same variable checks that the server reads each as the table it was read from.
    if (process.env.AM_DDL_ROUND_TRIPS) fs.writeFileSync(process.env.AM_DDL_ROUND_TRIPS, JSON.stringify(roundTrips));
});
