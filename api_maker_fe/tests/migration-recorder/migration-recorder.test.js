/* eslint-disable */
// The migration recorder of the panel : where a change of a table, a collection, an index or a database goes (a
// migration script every server runs), the pill which says it, the requests which carry it, and the view of what a
// script recorded.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular, PrimeNG and the services the components use
// are stand-ins ; rxjs is the real one.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const SERVICE = path.join(ROOT, 'src/app/services/models/migration-recorder.s');
const PILL = path.join(ROOT, 'src/app/shared/c/migration-recorder/migration-recorder.c');
const CHANGES = path.join(ROOT, 'src/app/modules/utility/databases-migration/recorded-changes/recorded-changes.c');
const DESIGNER = path.join(ROOT, 'src/app/modules/api-info/db-cell/table-designer/table-designer.c');
const MODEL = path.join(ROOT, 'src/app/modules/api-info/db-cell/table-designer/table-designer-model');

// ── Angular, PrimeNG, a browser, as much as the code uses of them ─────────────────────────────────────────────────────

class EventEmitter {
    constructor() { this.runs = []; }
    subscribe(run) { this.runs.push(run); return { unsubscribe: () => this.runs.splice(this.runs.indexOf(run), 1) }; }
    emit(value) { this.runs.slice().forEach(run => run(value)); }
}
const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': {
        Component: () => target => target, Injectable: () => target => target, Input: decorator, Output: decorator,
        ViewChild: decorator, HostListener: decorator, ChangeDetectionStrategy: { OnPush: 0, Default: 1 }, EventEmitter,
    },
    '@angular/common': { NgIf: {}, NgFor: {}, NgClass: {}, DatePipe: {} },
    '@angular/forms': { FormsModule: {} },
    '@angular/router': { RouterModule: {} },
    'primeng/tooltip': { TooltipModule: {} },
    'primeng/progressspinner': { ProgressSpinnerModule: {} },
    '../../../environments/environment': { environment: { BE_HOST_PORT_SITES: 'http://be.test/api/sites' } },
};

/** What the browser keeps : the choice of the recorder lives there. */
const stored = new Map();
const GLOBALS = {
    $: () => ({ modal() {} }),
    localStorage: {
        getItem: key => (stored.has(key) ? stored.get(key) : null),
        setItem: (key, value) => stored.set(key, String(value)),
        removeItem: key => stored.delete(key),
    },
    // The pill closes its menu when the page scrolls : it listens to the document.
    document: { body: { style: {} }, getElementById: () => null, querySelector: () => null, addEventListener() {}, removeEventListener() {} },
};

const loaded = new Map();

function load(file) {
    const source = `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        if (STAND_INS[id]) return STAND_INS[id];
        if (id === 'rxjs') return require('rxjs');
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : /^(common|src)\//.test(id) ? path.join(ROOT, id) : null;
        if (base && fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const recorder = load(SERVICE);
const { MigrationRecorderC } = load(PILL);
const changesView = load(CHANGES);
const { TableDesignerC } = load(DESIGNER);
const model = load(MODEL);

/** The service with a backend which answers what the test gives it, and what it said to the person. */
function service(user = 'u1', answers = {}) {
    const said = [];
    const asked = [];
    const http = {
        post: (url, body) => ({
            toPromise: async () => {
                asked.push({ url, body });
                const page = url.split('/').pop();
                return { success: true, data: typeof answers[page] === 'function' ? answers[page](body) : answers[page] };
            },
        }),
    };
    const authCS = { getUserId: () => user, getUserPath: () => 'shop' };
    const ns = {
        showSuccess: text => said.push(['success', text]),
        showWarning: text => said.push(['warning', text]),
        showInfo: text => said.push(['info', text]),
        showError: text => said.push(['error', text]),
        showErrorFromResponse: (_e, text) => said.push(['error', text]),
    };
    return { recorderS: new recorder.MigrationRecorderS(http, authCS, ns), said, asked, ns };
}

// ── Names ─────────────────────────────────────────────────────────────────────────────────────────────────────────────

test('a new script is named after what the change does, and never with a name there is', () => {
    const day = new Date(2026, 9, 22);
    assert.equal(recorder.suggestedScriptName('CREATE_TABLE', 'orders', [], day), 'create_orders');
    assert.equal(recorder.suggestedScriptName('ALTER_TABLE', 'public.orders', [], day), 'change_orders');
    assert.equal(recorder.suggestedScriptName('DROP_DATABASE', 'shop', [], day), 'remove_database_shop');
    assert.equal(recorder.suggestedScriptName('CREATE_TABLE', 'orders', ['create_orders', 'create_orders_2'], day), 'create_orders_3');
    assert.equal(recorder.suggestedScriptName('RUN_SCRIPT', 'whatever', [], day), 'script_20261022');
    assert.equal(recorder.suggestedScriptName('CREATE_TABLE', 'line items (v2)', [], day), 'create_line_items_v2');
    assert.equal(recorder.suggestedScriptName('CREATE_INDEX', '', [], day), 'index_20261022');
});

test('the name of a new script is one migration scripts take', () => {
    assert.equal(recorder.scriptNameProblem('add_orders v2-1'), '');
    assert.match(recorder.scriptNameProblem(''), /Name the new migration script/);
    assert.match(recorder.scriptNameProblem('orders.v2'), /\[a-zA-Z0-9_ -\]/);
    assert.match(recorder.scriptNameProblem('a'.repeat(101)), /100 letters/);
    assert.match(recorder.scriptNameProblem('add_orders', ['add_orders']), /there already/);
});

// ── The choice, kept for the account ──────────────────────────────────────────────────────────────────────────────────

test('where changes go is kept per account in the browser, a new script at first', () => {
    stored.clear();
    const first = service('u1').recorderS;
    assert.deepEqual(first.choice, { mode: 'new' });
    assert.equal(first.recording, true);
    first.choice = { mode: 'script', script: 'add_orders', newName: 'left out' };
    assert.deepEqual(JSON.parse(stored.get('am-migration-recorder:u1')), { mode: 'script', script: 'add_orders' });
    // Another page of the same account reads it ; another account has its own.
    assert.deepEqual(service('u1').recorderS.choice, { mode: 'script', script: 'add_orders' });
    assert.deepEqual(service('u2').recorderS.choice, { mode: 'new' });
    first.choice = { mode: 'off' };
    assert.equal(first.recording, false);
    // What the browser keeps of an older page, broken : a new script again.
    stored.set('am-migration-recorder:u3', '{ broken');
    assert.deepEqual(service('u3').recorderS.choice, { mode: 'new' });
});

test('a page which makes a change is told where it goes, or nothing when changes are not recorded', () => {
    stored.clear();
    const { recorderS } = service('u4');
    assert.equal(recorderS.bodyOf({ mode: 'off' }, 'CREATE_TABLE', { table: 'orders' }), undefined);
    assert.equal(recorderS.bodyOf({ mode: 'script' }, 'CREATE_TABLE', { table: 'orders' }), undefined, 'no script named');
    assert.deepEqual(
        recorderS.bodyOf({ mode: 'script', script: 'add_orders' }, 'ALTER_TABLE', { table: 'orders', summary: 'Change table orders' }),
        { operation: 'ALTER_TABLE', script: 'add_orders', table: 'orders', summary: 'Change table orders' },
    );
    assert.deepEqual(
        recorderS.bodyOf({ mode: 'new', newName: ' v2 ', newLabel: ' Version 2 ' }, 'CREATE_TABLE', { table: 'orders' }),
        { operation: 'CREATE_TABLE', newScript: { name: 'v2', label: 'Version 2' }, table: 'orders' },
    );
    // No name typed : one made of the change, free among the names the server listed.
    assert.deepEqual(
        recorderS.bodyOf({ mode: 'new' }, 'CREATE_TABLE', { table: 'orders' }, ['create_orders']).newScript,
        { name: 'create_orders_2', label: undefined },
    );
    // A database is no table : the name follows it, the change names no table.
    const database = recorderS.bodyOf({ mode: 'new' }, 'DROP_DATABASE', { name: 'shop' }, []);
    assert.equal(database.newScript.name, 'remove_database_shop');
    assert.equal(database.table, undefined);
    assert.equal(recorderS.bodyOf({ mode: 'script', script: 's' }, 'RUN_SCRIPT', { summary: 'x'.repeat(400) }).summary.length, 300);
});

test('what a page answers is told : a new script becomes the one of the next changes', () => {
    stored.clear();
    const { recorderS, said } = service('u5');
    const seen = [];
    recorderS.recorded$.subscribe(recorded => seen.push(recorded.script));
    const made = recorderS.told({ recorded: { script: 'create_orders', scriptId: 'id1', created: true, changeId: 'c1', summary: 'Create table orders', changes: 1 } });
    assert.equal(made.script, 'create_orders');
    assert.deepEqual(recorderS.choice, { mode: 'script', script: 'create_orders' });
    assert.deepEqual(said, [['success', 'Recorded into the new migration script create_orders. The next changes go there too.']]);
    recorderS.told({ recorded: { script: 'create_orders', created: false, changes: 3 } });
    assert.deepEqual(said[1], ['success', 'Recorded into the migration script create_orders (3 changes).']);
    assert.deepEqual(seen, ['create_orders', 'create_orders']);
    assert.equal(recorderS.told({ recordError: 'There is no migration script named "x".' }), null);
    assert.deepEqual(said[2], ['warning', 'The change was made, but not recorded : There is no migration script named "x".']);
    recorderS.told({ recordSkipped: 'Nothing was recorded : no statement which changes the database ran.' });
    assert.equal(said[3][0], 'info');
    assert.equal(recorderS.told(null), null);
    assert.equal(recorderS.told({}), null);
    assert.equal(said.length, 4);
});

test('the pages of the recorder are asked at their addresses, the list of scripts once', async () => {
    stored.clear();
    const scripts = [{ name: 'add_orders', recorder: true, changes: 2, pending: 0, canRecord: true }];
    let lists = 0;
    const { recorderS, asked } = service('u6', {
        scripts: () => { lists++; return scripts; },
        record: () => ({ recorded: { script: 'add_orders', changes: 3 } }),
        mark: body => ({ marked: body.ids.length, made: body.made }),
    });
    assert.deepEqual(await recorderS.scripts(), scripts);
    await recorderS.scripts();
    assert.equal(lists, 1, 'the list is read once');
    await recorderS.scripts(true);
    assert.equal(lists, 2);
    assert.equal(asked[0].url, 'http://be.test/api/sites/instances/shop/migration-recorder/scripts');
    // A name the server listed is never suggested.
    assert.equal(recorderS.bodyOf({ mode: 'new' }, 'CREATE_TABLE', { table: 'orders' }).newScript.name, 'create_orders');
    const answer = await recorderS.record({ script: 'add_orders' }, { operation: 'CREATE_INDEX' });
    assert.equal(answer.recorded.changes, 3);
    assert.deepEqual(asked.at(-1).body, { record: { script: 'add_orders' }, change: { operation: 'CREATE_INDEX' } });
    assert.deepEqual(await recorderS.mark('add_orders', ['a', 'b'], false), { marked: 2, made: false });
});

// ── The pill ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/** The pill, as Angular makes it, with the scripts the server lists. */
function pill(choice, scripts = []) {
    stored.clear();
    const be = service('u7', { scripts });
    be.recorderS.choice = choice;
    const host = { nativeElement: { contains: () => false, querySelector: () => null } };
    const component = new MigrationRecorderC(be.recorderS, host, { markForCheck() {} });
    return { component, be };
}

test('the pill says where the change goes, and why when it goes nowhere', async () => {
    const scripts = [
        { _id: 's1', name: 'add_orders', label: 'Orders', order: 2, recorder: true, changes: 2, canRecord: true },
        { _id: 's2', name: 'recompute', label: 'Recompute', order: 3, recorder: false, changes: 0, canRecord: false, why: 'not made by the recorder' },
    ];
    const { component } = pill({ mode: 'script', script: 'add_orders' }, scripts);
    component.operation = 'CREATE_TABLE';
    component.about = 'orders';
    component.ngOnInit();
    await component.load(true);
    assert.equal(component.on, true);
    assert.equal(component.label, 'add_orders');
    assert.equal(component.chosenScriptId, 's1');
    assert.match(component.tooltip, /^Create table is recorded into the migration script add_orders : every server/);
    // A script which takes no change comes last, with why.
    assert.deepEqual(component.listed.map(script => script.name), ['add_orders', 'recompute']);
    assert.equal(component.countOf(scripts[0]), '2 changes');

    // Off.
    component.pick({ mode: 'off' });
    assert.equal(component.on, false);
    assert.equal(component.label, 'Not recorded');
    assert.match(component.tooltip, /this server only/);

    // A new script : the name typed, or one made of the change.
    component.pickNew();
    assert.equal(component.label, 'New script : create_orders');
    component.newName = 'orders.v2';
    component.newTyped();
    assert.match(component.nameProblem, /\[a-zA-Z0-9_ -\]/);
    component.newName = 'orders_v2';
    component.newTyped();
    assert.equal(component.nameProblem, '');
    assert.equal(component.label, 'New script : orders_v2');
    assert.deepEqual(component.recorderS.choice, { mode: 'new', newName: 'orders_v2' });

    // A script which takes no change can not be chosen.
    component.pickScript(scripts[1]);
    assert.equal(component.recorderS.choice.mode, 'new');
});

test('a removed script is said, and the pill is off', async () => {
    const { component } = pill({ mode: 'script', script: 'gone' }, [{ name: 'other', canRecord: true, recorder: true, changes: 1 }]);
    await component.load(true);
    assert.equal(component.missing, true);
    assert.equal(component.on, false);
    assert.equal(component.label, 'gone (removed)');
    assert.equal(component.tooltip, 'The migration script gone is not there any more : choose another one.');
});

// ── The view of what a script recorded ────────────────────────────────────────────────────────────────────────────────

test('what became of a change here is said in words', () => {
    const { stateOf, statementTexts, designText } = changesView;
    assert.equal(stateOf({ here: null }).label, 'Waits to be made here');
    assert.equal(stateOf({ here: { status: 'APPLIED', how: 'RECORDED_HERE' } }).tone, 'on');
    assert.equal(stateOf({ here: { status: 'APPLIED', how: 'MARKED' } }).label, 'Taken as made here');
    // A run which found what the change makes there already (it never ran here).
    const found = stateOf({ here: { status: 'APPLIED', how: 'FOUND' } });
    assert.deepEqual([found.label, found.tone], ['Found here', 'on']);
    assert.match(found.detail, /nothing ran/);
    assert.match(stateOf({ here: { status: 'APPLIED', how: 'RUN', millis: 12.4 } }).detail, /in 12 ms/);
    const failed = stateOf({ here: { status: 'FAILED', error: 'statement 2 : no table b', statementsRan: 1 } });
    assert.equal(failed.tone, 'bad');
    assert.equal(failed.detail, 'statement 2 : no table b 1 of its statements ran : the next run starts after them.');
    assert.deepEqual(statementTexts({ statements: [['CREATE TABLE a (', '  id INT', ')'], 'DROP TABLE b'] }), ['CREATE TABLE a (\n  id INT\n)', 'DROP TABLE b']);
    assert.deepEqual(statementTexts({}), []);
    assert.equal(designText({ operation: 'CREATE_TABLE' }), '');
    assert.deepEqual(JSON.parse(designText({ design: { name: 'shop' }, force: true })), { design: { name: 'shop' }, force: true });
});

test('the editor of the script is told what became of each change here, by its id', () => {
    const { recordedStatesOf } = changesView;
    const states = recordedStatesOf({
        changes: [
            { id: 'a', here: { status: 'APPLIED', how: 'RECORDED_HERE', at: '2026-10-23T01:28:34.555Z' } },
            { id: 'b', here: { status: 'FAILED', error: "Unknown table 'uuuu'", at: { $date: '2026-10-23T01:31:07.136Z' } } },
            { id: 'c', here: null },
            { id: 'd', here: { status: 'APPLIED', how: 'MARKED', at: { $date: { $numberLong: '1792720000000' } } } },
            { here: null },
        ],
    });
    assert.deepEqual(Object.keys(states), ['a', 'b', 'c', 'd']);
    assert.deepEqual(states.a, { tone: 'on', label: 'Made here', detail: 'The panel of this server made it, and recorded it.', at: '2026-10-23T01:28:34.555Z' });
    assert.deepEqual([states.b.tone, states.b.label, states.b.detail, states.b.at], ['bad', 'Failed here', "Unknown table 'uuuu'", '2026-10-23T01:31:07.136Z']);
    assert.deepEqual([states.c.tone, states.c.label, states.c.at], ['warn', 'Waits to be made here', undefined]);
    assert.deepEqual([states.d.tone, states.d.at], ['info', new Date(1792720000000).toISOString()]);
    assert.deepEqual(recordedStatesOf(null), {});
});

/** A statement as the recorder writes it between backticks : what the editor reads its language from. */
const betweenBackticks = text => text.replace(/\\/g, '\\\\').replace(/`/g, '\\`').replace(/\$\{/g, '\\${');

test('the statements of a change are coloured as their language, the way the editor colours them', () => {
    const { statementDialect, statementTokens } = load(path.join(ROOT, 'src/app/modules/utility/databases-migration/recorded-changes/statement-tokens'));
    const editor = require('../../src/assets/public/monaco-editor/recorded-changes.js');
    const samples = {
        'CREATE TABLE IF NOT EXISTS `uuuu` (\n    `id` BIGINT NOT NULL AUTO_INCREMENT,\n    PRIMARY KEY (`id`)\n) ENGINE = InnoDB': 'mysql',
        'INSERT INTO a VALUES ("x", `y`)': 'mysql',
        'ALTER TABLE "public"."orders" ADD COLUMN "note" TEXT': 'pgsql',
        'db.createCollection("people", {})': 'javascript',
        'UPDATE orders SET status = 1': 'sql',
        '\n  UPDATE `a` SET b = 1': 'mysql',
    };
    for (const [text, dialect] of Object.entries(samples)) {
        assert.equal(statementDialect(text), dialect, text);
        assert.equal(editor.dialectOf(betweenBackticks(text)), dialect, `the editor : ${text}`);
        // Joined, the pieces are the statement.
        assert.equal(statementTokens(text, dialect).map(token => token.text).join(''), text);
    }
    const kinds = (text, dialect) => statementTokens(text, dialect).filter(token => token.kind).map(token => `${token.kind}:${token.text}`);
    assert.deepEqual(kinds("ALTER TABLE `a` ADD `b` INT NOT NULL DEFAULT 'x''y' -- why\n# mine", 'mysql'), ['k:ALTER', 'k:TABLE', 'i:`a`', 'k:ADD', 'i:`b`', 'k:INT', 'k:NOT', 'k:NULL', 'k:DEFAULT', "s:'x''y'", 'c:-- why', 'c:# mine']);
    assert.deepEqual(kinds('UPDATE "t" SET "d" = NOW(), "n" = 12.5 /* a\nb */', 'pgsql'), ['k:UPDATE', 'i:"t"', 'k:SET', 'i:"d"', 'f:NOW', 'i:"n"', 'n:12.5', 'c:/* a\nb */']);
    assert.deepEqual(kinds("SELECT [a] FROM t WHERE b = N'x' AND c = \"d\"", 'sql'), ['k:SELECT', 'i:[a]', 'k:FROM', 'k:WHERE', "s:N'x'", 'k:AND', 'i:"d"']);
    assert.deepEqual(kinds('db.createCollection("people", { capped: true, size: 5 }) // the people', 'javascript'), ['s:"people"', 'k:true', 'n:5', 'c:// the people']);
    // A text MySQL escapes with a backslash ; another database keeps the backslash in the text.
    assert.deepEqual(kinds("SELECT 'a\\'b' x", 'mysql'), ['k:SELECT', "s:'a\\'b'"]);
    assert.deepEqual(kinds("SELECT 'a\\' x", 'pgsql'), ['k:SELECT', "s:'a\\'"]);
    assert.deepEqual(statementTokens('', 'sql'), []);
});

test('the dialog shows each statement coloured once per reading of the list, and copies it', async () => {
    const said = [];
    const copied = [];
    const ns = { showSuccess: text => said.push(['success', text]), showWarning: text => said.push(['warning', text]), showErrorFromResponse: () => {} };
    const generalS = { copyToClipboard: async text => { copied.push(text); return copied.length === 1; } };
    const recorderS = { changes: async () => ({ script: 's', changes: [{ id: 'a', statements: ['DROP TABLE `a`'], here: null }], pending: 1 }) };
    const view = new changesView.RecordedChangesC(recorderS, {}, ns, {}, generalS, { detectChanges() {} });
    await view.show('s', 'id1');
    const [change] = view.changes;
    const views = view.viewsOf(change);
    assert.equal(views.length, 1);
    assert.equal(views[0].dialect, 'mysql');
    assert.deepEqual(views[0].tokens.map(token => token.kind), ['k', '', 'k', '', 'i']);
    assert.equal(view.viewsOf(change), views, 'read once');
    await view.load();
    assert.notEqual(view.viewsOf(view.changes[0]), views, 'read again with the list');
    await view.copy('DROP TABLE `a`');
    await view.copy('DROP TABLE `a`');
    assert.deepEqual(copied, ['DROP TABLE `a`', 'DROP TABLE `a`']);
    assert.deepEqual(said, [['success', 'The statement is copied.'], ['warning', 'The statement could not be copied : select it and copy it.']]);
});

// ── A summary of a change of a table ──────────────────────────────────────────────────────────────────────────────────

test('a change of a table is summed up in a line', () => {
    const design = { columns: [{}, {}, {}], indexes: [{}], foreignKeys: [{}, {}] };
    assert.equal(model.recordedSummary({ kind: 'MYSQL_DB' }, 'create', design, 'orders'), 'Create table orders : 3 columns, 1 index, 2 foreign keys');
    assert.equal(model.recordedSummary({ kind: 'MONGO_DB' }, 'create', { columns: [{}], indexes: [{}, {}] }, 'users'), 'Create collection users : 1 field, 2 indexes');
    const changes = [
        { what: 'column', action: 'add', name: 'note' },
        { what: 'column', action: 'drop', name: 'old' },
        { what: 'index', action: 'add', name: 'note_1' },
        { what: 'check', action: 'change', name: 'positive' },
    ];
    assert.equal(model.recordedSummary({ kind: 'POSTGRE_SQL_DB' }, 'edit', design, 'public.orders', changes),
        'Change table public.orders : add column note, drop column old, add index note_1, and 1 more');
    assert.equal(model.recordedSummary({ kind: 'MONGO_DB' }, 'edit', design, 'users', []), 'Change collection users');
});

// ── The designer sends where its changes go ───────────────────────────────────────────────────────────────────────────

/** The designer with a backend which keeps what it is asked to run. */
function designer(choice) {
    stored.clear();
    const be = service('u8', { scripts: [] });
    be.recorderS.choice = choice;
    const ran = [];
    const instanceS = {
        generateTableScript: async () => ({ data: { valid: true, script: 'CREATE TABLE `orders` (`id` INT)', statements: ['CREATE TABLE `orders` (`id` INT)'], issues: [] } }),
        runScript: async (_instance, body) => {
            ran.push(body);
            const report = { statements: [], done: 1, failed: 0, rolledBack: 0, skipped: 0, millis: 1, transaction: null };
            if (body.record) report.recorded = { script: body.record.script || body.record.newScript.name, created: !body.record.script, changes: 1 };
            return { data: report };
        },
    };
    const notificationS = { showSuccess() {}, showError() {}, showInfo() {}, showWarning() {}, showErrorFromResponse() {}, showErrorMessageFromErrorObject() {} };
    const schemaSyncS = { choice: 'never' };
    const component = new TableDesignerC(instanceS, notificationS, {}, {}, { detectChanges() {} }, { run: run => run() }, schemaSyncS, be.recorderS);
    component.ctx = { instanceName: 'mysql8', database: 'shop', tables: [] };
    component.meta = { kind: 'MYSQL_DB', features: { transactions: false } };
    component.mode = 'create';
    component.design = { name: 'orders', columns: [{ uid: 'c1', name: 'id', type: 'INT' }], indexes: [], foreignKeys: [], checks: [] };
    return { component, ran, be };
}

test('the designer : a table made is recorded where the person chose, and the next change goes there too', async () => {
    const { component, ran, be } = designer({ mode: 'new' });
    assert.equal(component.recordOperation, 'CREATE_TABLE');
    assert.equal(component.recordAbout, 'orders');
    await component.createTable();
    assert.equal(ran.length, 1);
    assert.deepEqual(ran[0].record, {
        operation: 'CREATE_TABLE',
        newScript: { name: 'create_orders', label: undefined },
        table: 'orders',
        summary: 'Create table orders : 1 column',
    });
    // The new script is the one of the next changes.
    assert.deepEqual(be.recorderS.choice, { mode: 'script', script: 'create_orders' });
    component.tab = 'script';
    assert.equal(component.recordOperation, 'RUN_SCRIPT');
});

test('the designer : nothing is recorded when the person said not to', async () => {
    const { component, ran } = designer({ mode: 'off' });
    await component.createTable();
    assert.equal(ran.length, 1);
    assert.equal('record' in ran[0], false);
});

test('the designer says what it made first, then where it was recorded', async () => {
    const { component, be } = designer({ mode: 'new' });
    // What the designer says and what the recorder says, in the order the person sees them.
    component.notificationS = { ...component.notificationS, showSuccess: text => be.said.push(['success', text]) };
    await component.createTable();
    assert.deepEqual(be.said, [
        ['success', 'The table orders is made.'],
        ['success', 'Recorded into the new migration script create_orders. The next changes go there too.'],
    ]);
});

test('the designer : a script of the editor is recorded into the script chosen', async () => {
    const { component, ran } = designer({ mode: 'script', script: 'add_orders' });
    component.tab = 'script';
    component.script = 'INSERT INTO orders VALUES (1)';
    component.instanceS = undefined;
    // The split of the script, as the server answers it : one statement, nothing removed.
    component['instanceS'] = {
        splitScript: async () => ({ data: { statements: [{ line: 1, text: 'INSERT INTO orders VALUES (1)' }], problem: null } }),
        runScript: async (_instance, body) => { ran.push(body); return { data: { statements: [], done: 1, failed: 0, rolledBack: 0, skipped: 0, millis: 1, transaction: null } }; },
    };
    await component.runScript();
    assert.equal(ran.length, 1);
    assert.deepEqual(ran[0].record, { operation: 'RUN_SCRIPT', script: 'add_orders' });
});

// ── The templates ─────────────────────────────────────────────────────────────────────────────────────────────────────

/** Every element of a template, inside the ones of `*ngIf` and the others. */
function* elements(nodes) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.inputs) yield node;
        yield* elements(node.children);
    }
}

test('the dialogs which make a change show the pill of the recorder', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const pills = (file) => {
        const html = fs.readFileSync(path.join(ROOT, file), 'utf8');
        const parsed = parseTemplate(html, file, { preserveWhitespaces: false });
        assert.deepEqual(parsed.errors || [], [], file);
        return [...elements(parsed.nodes)].filter(node => node.name === 'app-migration-recorder');
    };
    const inputs = node => node.inputs.map(input => input.name).sort();
    const designerPill = pills('src/app/modules/api-info/db-cell/table-designer/table-designer.c.html');
    assert.equal(designerPill.length, 1);
    assert.deepEqual(inputs(designerPill[0]), ['about', 'operation', 'up']);
    assert.equal(pills('src/app/modules/api-info/db-cell/drop-dialog/drop-dialog.c.html').length, 1);
    const form = pills('src/app/modules/api-info/db-cell/databases/databases-form/databases-form.c.html');
    assert.deepEqual(inputs(form[0]), ['about', 'operation', 'up']);
    assert.equal(pills('src/app/modules/api-info/db-cell/collections/index-list/index-list.c.html').length, 1);
    assert.equal(pills('src/app/modules/api-info/db-cell/collections/collections.c.html').length, 1);
    // The pill itself, and the view of a script.
    for (const file of ['src/app/shared/c/migration-recorder/migration-recorder.c.html', 'src/app/modules/utility/databases-migration/recorded-changes/recorded-changes.c.html']) {
        const parsed = parseTemplate(fs.readFileSync(path.join(ROOT, file), 'utf8'), file, { preserveWhitespaces: false });
        assert.deepEqual(parsed.errors || [], [], file);
    }
});
