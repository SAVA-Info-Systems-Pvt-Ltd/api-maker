/* eslint-disable */
// APIs Security Report, the dialog of an action (security-fix-dialog) : the row scoping pre-hook has two tabs (its
// settings, then its code with the language) on the p-tabView of the dialogs, the help of every field is behind a help
// icon, the same in the dialog of a skip, and what the action still needs is said on the Settings tab and in the
// footer. Every kind of action is drawn with the dialog kit (modals.scss) : a headline, label left and control right,
// tiles, a framed list, the dialogs of code as tall as the window.
//
//   node --test tests/
//
// The component is the real one, its TypeScript transpiled here. Angular, jQuery and the backend are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const COMPONENT = path.join(ROOT, 'src/app/modules/permissions/security-report/security-fix-dialog/security-fix-dialog.c');
const TEMPLATE = `${COMPONENT}.html`;

const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': {
        Component: () => target => target, Input: decorator, ViewChild: decorator,
        ChangeDetectionStrategy: { OnPush: 0, Default: 1 }, ChangeDetectorRef: class {},
    },
    'src/environments/environment': { environment: { BE_HOST_PORT: 'http://localhost' } },
};
const GLOBALS = { $: () => ({ modal() {} }), setTimeout: () => 0, clearTimeout: () => undefined };

const loaded = new Map();

function load(file) {
    const source = file.endsWith('.ts') ? file : `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        if (STAND_INS[id]) return STAND_INS[id];
        if (/types\/monaco\/monaco$/.test(id)) return { editor: {} };
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : null;
        if (base && fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const { SecurityFixDialogC } = load(COMPONENT);
const { ESecurityActionKind, ESecurityCategory, ESecuritySeverity, SECURITY_API_FAMILIES } = load(path.join(ROOT, 'src/app/enums/shared/security/ESecurityReport'));

function dialog() {
    const previews = [];
    const securityReportS = { preview: (request) => { previews.push(request); return new Promise(() => undefined); } };
    const component = new SecurityFixDialogC({}, {}, { getUserId: () => 'u1' }, securityReportS, { detectChanges() {}, markForCheck() {} });
    return { component, previews };
}

const FINDING = {
    key: 'k1', title: 'The users table "customers" is reachable through the generated APIs', severity: ESecuritySeverity.HIGH,
    category: ESecurityCategory.ROW_GATE, target: { collectionName: 'customers', databaseName: 'inventory_security' }, suggestedCode: '// code',
};

const rowScope = (params = {}) => ({
    kind: ESecurityActionKind.ADD_ROW_SCOPE_HOOK, label: 'Add a row scoping pre-hook', description: 'Installs a collection level pre-hook.',
    params: { ownerColumn: '_id', identity: 'AMDB', identityField: '_id', hookName: 'Row scope - customers', codeLanguage: 'typescript', ...params },
    choices: { identities: [{ identity: 'AMDB', identityField: '_id', label: 'authAMDB._id' }], ownerColumns: [{ name: '_id', score: 100, reason: 'the row of the person' }], columns: ['_id', 'name'] },
});

test('the row scoping hook opens on its Settings tab, every time', () => {
    const { component } = dialog();
    component.show(FINDING, rowScope(), async () => true);
    assert.equal(component.tab, 'settings');
    assert.equal(component.tabIndex, 0);
    component.showTab('code');
    assert.equal(component.tab, 'code');
    assert.equal(component.tabIndex, 1, 'the p-tabView shows the Code tab');
    component.show(FINDING, rowScope(), async () => true);
    assert.equal(component.tab, 'settings', 'a dialog opened again starts on its settings');
    assert.equal(component.tabIndex, 0);
});

test('the p-tabView moves the tab : its index is the tab', () => {
    const { component } = dialog();
    component.show(FINDING, rowScope(), async () => true);
    component.tabIndex = 1;
    assert.equal(component.tab, 'code');
    component.tabIndex = 0;
    assert.equal(component.tab, 'settings');
    component.tabIndex = 7;
    assert.equal(component.tab, 'settings', 'an index of no tab is the first tab');
});

const ACTIONS = {
    replace: { kind: ESecurityActionKind.REPLACE_HOOK_CODE, label: 'Rewrite the hook to cover every API', params: { ownerColumn: '_id', identity: 'AMDB', identityField: '_id' }, choices: rowScope().choices },
    guard: { kind: ESecurityActionKind.ADD_INTERNAL_GUARD, label: 'Let internal calls through', params: {} },
    codeFix: { kind: ESecurityActionKind.APPLY_CODE_FIX, label: 'Apply the fix', params: {} },
    token: { kind: ESecurityActionKind.REQUIRE_TOKEN_ACCESS, label: 'Require a token', params: {} },
    person: { kind: ESecurityActionKind.REQUIRE_PERSON_TOKEN, label: 'Require a person token', params: { providerNames: ['shop_users'] }, choices: { providers: [{ name: 'shop_users', generatorType: 'AMDB' }] } },
    narrow: { kind: ESecurityActionKind.NARROW_GROUP, label: 'Turn the flag off', params: { flag: 'allSystemApis', mode: 'off' } },
    revoke: { kind: ESecurityActionKind.REVOKE_GRANT, label: 'Revoke these system APIs', params: { grantField: 'systemApiNames', grantValues: ['EXECUTE_PLAIN_QUERY', 'GET_SECRET'] } },
    skip: { kind: ESecurityActionKind.SKIP, label: 'Skip this finding', params: {} },
    owner: { kind: ESecurityActionKind.SET_ROW_ACCESS, label: 'Limit persons to their own rows', params: { rowAccess: 'owner', ownerColumn: '_id', identity: 'AMDB', identityField: '_id' }, choices: rowScope().choices },
    shared: { kind: ESecurityActionKind.SET_ROW_ACCESS, label: 'Everybody may read these rows', params: { rowAccess: 'shared' } },
    columns: { kind: ESecurityActionKind.MARK_WRITABLE_COLUMNS, label: 'Persons may write them', params: { columns: ['balance', 'role'] } },
    writes: { kind: ESecurityActionKind.SET_SERVER_WRITES, label: 'The server writes them', params: { columns: ['balance', 'status'], types: { balance: 'number', status: 'text' } }, choices: { columns: ['balance', 'status'], values: { balance: '0' } } },
    publicAccess: { kind: ESecurityActionKind.SET_PUBLIC_ACCESS, label: 'Say who calls it', params: { customApiId: 'c1', reason: '' }, choices: { checks: ['SIGNATURE', 'SHARED_KEY', 'STORED_KEY', 'NONE'] } },
    secret: { kind: ESecurityActionKind.MOVE_SECRET, label: 'Move all 2 places to one secret', params: { secretKey: 'common.apiToken', places: [{ what: 'Custom API "pay"' }, { what: 'Scheduler "nightly"' }] } },
};

test('a dialog of code takes the height of the window, a dialog of a form keeps its size', () => {
    const { component } = dialog();
    for (const [name, action] of [['row scope', rowScope()], ['replace', ACTIONS.replace], ['guard', ACTIONS.guard], ['code fix', ACTIONS.codeFix], ['token', ACTIONS.token],
        ['owner', ACTIONS.owner], ['shared', ACTIONS.shared], ['columns', ACTIONS.columns], ['writes', ACTIONS.writes], ['public', ACTIONS.publicAccess]]) {
        component.show(FINDING, action, async () => true);
        assert.equal(component.fills, true, name);
    }
    for (const name of ['person', 'narrow', 'revoke', 'skip', 'secret']) {
        component.show(FINDING, ACTIONS[name], async () => true);
        assert.equal(component.fills, false, name);
    }
});

test('the header carries the icon of the button which opened the dialog', () => {
    const { securityActionIcon } = load(path.join(ROOT, 'src/app/modules/permissions/security-report/security-report-labels'));
    const { component } = dialog();
    for (const action of [rowScope(), ...Object.values(ACTIONS)]) {
        component.show(FINDING, action, async () => true);
        assert.equal(component.actionIcon, securityActionIcon(action.kind), action.kind);
        assert.match(component.actionIcon, /^fas fa-/);
    }
    component.show(FINDING, ACTIONS.skip, async () => true);
    assert.equal(component.actionIcon, 'fas fa-forward');
});

test('the headline says where the finding is, and how grave it is', () => {
    const { component } = dialog();
    component.show({ ...FINDING, target: { instanceName: 'mongo_main', databaseName: 'shop', collectionName: 'orders' } }, ACTIONS.person, async () => true);
    assert.deepEqual(component.trail, ['mongo_main', 'shop', 'orders']);
    assert.equal(component.targetLabel, null);
    assert.equal(component.severityLabel, 'High');
    component.show({ ...FINDING, severity: ESecuritySeverity.CRITICAL, target: { groupName: 'shop_app' } }, ACTIONS.narrow, async () => true);
    assert.deepEqual(component.trail, []);
    assert.deepEqual(component.targetLabel, { kind: 'Group', value: 'shop_app' });
    assert.equal(component.severityLabel, 'Critical');
    assert.equal(component.docsUrl, 'https://docs.apimaker.dev/v4/docs/apis-security/api-security-report.html');
    component.show({ ...FINDING, docsUrl: 'https://docs.apimaker.dev/x.html' }, ACTIONS.skip, async () => true);
    assert.equal(component.docsUrl, 'https://docs.apimaker.dev/x.html', 'the docs of the finding when it names them');
});

test('the footer says what the action still needs', () => {
    const { component } = dialog();
    component.show(FINDING, rowScope({ ownerColumn: '', hookName: '' }), async () => true);
    assert.equal(component.footTodo, 'Fill in : Owner column, Hook name');
    component.show(FINDING, ACTIONS.person, async () => true);
    assert.equal(component.footTodo, '');
    component.params.providerNames = [];
    assert.equal(component.footTodo, 'Choose : Auth providers');
    assert.equal(component.canApply(), false);
    component.show(FINDING, ACTIONS.revoke, async () => true);
    assert.equal(component.footTodo, '');
    component.toggleAllGrants();
    assert.equal(component.footTodo, 'Check at least one grant');
    component.show(FINDING, ACTIONS.skip, async () => true);
    assert.equal(component.footTodo, 'Fill in : Reason');
    component.params.reason = 'Reference data';
    assert.equal(component.footTodo, '');
    component.show(FINDING, { ...ACTIONS.replace, params: { ownerColumn: '' } }, async () => true);
    assert.equal(component.footTodo, 'Fill in : Owner column', 'the identity comes from the first choice');
    component.show(FINDING, ACTIONS.guard, async () => true);
    assert.equal(component.footTodo, '', 'a change of code waits for its preview, it asks for nothing');
});

test('whose the rows are : the owner column and the identity, as the hook asks them', () => {
    const { component, previews } = dialog();
    component.show(FINDING, ACTIONS.owner, async () => true);
    assert.equal(component.isRowOwner, true);
    assert.equal(component.footTodo, '');
    assert.deepEqual([previews.length, previews[0].kind, previews[0].params.ownerColumn, previews[0].params.rowAccess], [1, 'SET_ROW_ACCESS', '_id', 'owner'], 'the change is asked at once');
    component.params.ownerColumn = '';
    assert.equal(component.footTodo, 'Fill in : Owner column');
    assert.equal(component.canApply(), false);
    // A table everybody may read asks for nothing.
    component.show(FINDING, ACTIONS.shared, async () => true);
    assert.equal(component.isRowOwner, false);
    assert.equal(component.waitsForAnswer, false);
    assert.equal(previews[1].params.rowAccess, 'shared');
});

test('settings which need an answer ask for no change before it is there', async () => {
    const { component, previews } = dialog();
    component.show(FINDING, ACTIONS.publicAccess, async () => true);
    assert.equal(component.footTodo, 'Fill in : How it knows its callers, Who calls it');
    assert.equal(component.waitsForAnswer, true);
    assert.equal(previews.length, 0);
    assert.equal(component.preview, null);
    assert.equal(component.canApply(), false);
    component.params.check = 'SIGNATURE';
    assert.equal(component.footTodo, 'Fill in : Who calls it');
    component.params.reason = '  ';
    assert.equal(component.footTodo, 'Fill in : Who calls it');
    component.params.reason = 'Stripe sends its payments here';
    assert.equal(component.waitsForAnswer, false);
    component.refreshPreview();
    assert.deepEqual([previews.length, previews[0].params.check], [1, 'SIGNATURE']);
    assert.match(component.checkHelp, /A signature : [\s\S]*A shared key : [\s\S]*Nobody has to be known : /);
});

test('the columns persons may write are chosen from the ones of the finding', () => {
    const { component } = dialog();
    component.show(FINDING, ACTIONS.columns, async () => true);
    assert.deepEqual(component.columnOptions, [{ label: 'balance', value: 'balance' }, { label: 'role', value: 'role' }]);
    component.params.columns.pop();
    assert.deepEqual(ACTIONS.columns.params.columns, ['balance', 'role'], 'the action of the report is left as it was');
    component.params.columns = [];
    assert.equal(component.footTodo, 'Choose : Columns');
});

test('the values the server writes : the ones the report proposes, and only the ones which are filled in are sent', async () => {
    const { component, previews } = dialog();
    component.show(FINDING, ACTIONS.writes, async () => true);
    assert.deepEqual({ ...component.params.values }, { balance: '0' });
    assert.equal(component.footTodo, '');
    component.params.values.status = '  OPEN ';
    component.refreshPreview();
    const sent = previews[previews.length - 1].params;
    assert.deepEqual({ ...sent.values }, { balance: '0', status: 'OPEN' });
    assert.deepEqual({ ...sent.types }, { balance: 'number', status: 'text' });
    // A column left empty stays the persons' own.
    component.params.values = { balance: '', status: 'OPEN' };
    component.refreshPreview();
    assert.deepEqual({ ...previews[previews.length - 1].params.values }, { status: 'OPEN' });
    component.params.values = { balance: ' ', status: '' };
    assert.equal(component.footTodo, 'Fill in : the value of one column at least');
    assert.equal(component.canApply(), false);
    assert.deepEqual(ACTIONS.writes.choices.values, { balance: '0' }, 'the action of the report is left as it was');
});

test('callers with a key of their own : the dialog asks where the keys stand', () => {
    const { component, previews } = dialog();
    component.show(FINDING, ACTIONS.publicAccess, async () => true);
    Object.assign(component.params, { check: 'STORED_KEY', reason: 'Programs of our customers' });
    assert.equal(component.hasStoredKeys, true);
    assert.equal(component.footTodo, 'Fill in : Table, Column');
    Object.assign(component.params, { table: 'users', column: 'apiTokenHash' });
    assert.equal(component.footTodo, '');
    component.refreshPreview();
    assert.deepEqual([previews[previews.length - 1].params.table, previews[previews.length - 1].params.column], ['users', 'apiTokenHash']);
    // Another check has no table : what was typed for it is not sent.
    component.params.check = 'SIGNATURE';
    component.refreshPreview();
    assert.equal('table' in previews[previews.length - 1].params, false);
});

test('a secret moves to a key with a dot in it, and the dialog lists the code which holds it', () => {
    const { component, previews } = dialog();
    component.show(FINDING, ACTIONS.secret, async () => true);
    assert.equal(component.canApply(), true);
    assert.equal(previews.length, 0, 'several pieces of code change : there is no one change to show');
    for (const key of ['', 'apiToken', '.apiToken', 'common.', 'common.api-token', 'common.1st', 'a b.c']) {
        component.params.secretKey = key;
        assert.match(component.footTodo, /^Fill in : Key/, key);
        assert.equal(component.canApply(), false, key);
    }
    component.params.secretKey = ' partner.webhook_secret2 ';
    assert.equal(component.canApply(), true);
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    const part = block(html, '<!-- MOVE_SECRET', '<!-- NARROW_GROUP -->');
    assert.match(part, /\*ngFor="let p of params\.places"/);
    assert.match(part, /Change the secret itself afterwards/);
});

test('the editor of the change goes with it, and the next change brings its own', async () => {
    const { component } = dialog();
    const shown = [];
    const editor = { initDiffEditor: (before, after) => shown.push([before, after]) };
    let answer = { before: 'a', after: 'b' };
    component.securityReportS = { preview: async () => ({ data: answer }) };
    component.show(FINDING, ACTIONS.owner, async () => true);
    await component.refreshPreview();
    component.diffReady(editor);
    assert.deepEqual(shown, [['a', 'b']]);
    answer = { refused: 'The custom API was not found.' };
    await component.refreshPreview();
    assert.equal(component.diffEditor, null, 'the page has no editor any more');
    answer = { before: 'a', after: 'c' };
    await component.refreshPreview();
    assert.deepEqual(shown, [['a', 'b']], 'nothing is written into the editor which is gone');
    component.diffReady(editor);
    assert.deepEqual(shown, [['a', 'b'], ['a', 'c']]);
    assert.equal(component.canApply(), true);
});

test('the grants of a revoke : one click checks or unchecks a row, one link all of them', () => {
    const { component } = dialog();
    component.show(FINDING, ACTIONS.revoke, async () => true);
    assert.equal(component.checkedGrantCount, 2);
    component.toggleGrant('GET_SECRET');
    assert.equal(component.isGrantChecked('GET_SECRET'), false);
    assert.equal(component.checkedGrantCount, 1);
    component.toggleAllGrants();
    assert.equal(component.checkedGrantCount, 2, 'some unchecked : all are checked');
    component.toggleAllGrants();
    assert.equal(component.checkedGrantCount, 0, 'all checked : none is');
    assert.equal(component.canApply(), false);
    assert.deepEqual(ACTIONS.revoke.params.grantValues, ['EXECUTE_PLAIN_QUERY', 'GET_SECRET'], 'the action of the report is left as it was');
});

test('the way a group is narrowed : a flag which can not be frozen is only turned off', () => {
    const { component } = dialog();
    component.show(FINDING, ACTIONS.narrow, async () => true);
    component.pickMode('freeze');
    assert.equal(component.params.mode, 'off', 'allSystemApis can not be written as grants');
    component.show(FINDING, { ...ACTIONS.narrow, params: { flag: 'allCollections', mode: 'off' } }, async () => true);
    component.pickMode('freeze');
    assert.equal(component.params.mode, 'freeze');
    component.pickMode('off');
    assert.equal(component.params.mode, 'off');
});

test('a group narrowed without some APIs says which, and asks for just that', async () => {
    const { component } = dialog();
    const asked = [];
    const without = ['SCHEMA_POST_AGGREGATE', 'GEN_POST_AGGREGATE'];
    const freeze = { kind: ESecurityActionKind.NARROW_GROUP, label: 'Freeze to an allow-list without aggregate', params: { groupId: 'g1', flag: 'allInstanceApis', mode: 'freeze', without } };
    component.show(FINDING, freeze, async (request) => { asked.push(request); return true; });
    assert.equal(component.leftOut, 'Aggregate', 'one word for the API with a schema and the one without');
    component.pickMode('off');
    assert.equal(component.leftOut, 'Aggregate', 'also when the flag is only turned off');
    component.pickMode('freeze');
    await component.submit();
    assert.equal(asked.length, 1);
    const { groupId, flag, mode } = asked[0].params;
    assert.deepEqual({ groupId, flag, mode, without: asked[0].params.without }, { groupId: 'g1', flag: 'allInstanceApis', mode: 'freeze', without });
    // Many APIs are said in a few words, not one by one.
    const generated = { ...freeze, params: { ...freeze.params, without: SECURITY_API_FAMILIES.QUERY_FIND.concat(SECURITY_API_FAMILIES.BODY_FIND, SECURITY_API_FAMILIES.STAMP_OWNER, SECURITY_API_FAMILIES.UNSCOPABLE).filter(id => id.startsWith('GEN_')) } };
    component.show(FINDING, generated, async () => true);
    assert.equal(component.leftOut, 'generated APIs');
    component.show(FINDING, ACTIONS.narrow, async () => true);
    assert.equal(component.leftOut, '', 'nothing is left out of any other');
    const narrow = block(fs.readFileSync(TEMPLATE, 'utf8'), '<!-- NARROW_GROUP -->', '<!-- REVOKE_GRANT -->');
    const said = [...narrow.matchAll(/leftOut \? '([^']+)' \+ leftOut/g)].map(match => match[1]);
    assert.deepEqual(said, ['Explicit grants, without ', 'Explicit grants stay, without '], 'both ways say it');
    // (A tile shows about 46 letters on one line.)
    for (const words of said) assert.ok((words + 'generated APIs').length <= 46, words);
});

test('what the hook still needs is named, and only for the row scoping hook', () => {
    const { component } = dialog();
    component.show(FINDING, rowScope(), async () => true);
    assert.deepEqual(component.missingFields, []);
    component.params.ownerColumn = '';
    component.params.hookName = '   ';
    assert.deepEqual(component.missingFields, ['Owner column', 'Hook name']);
    assert.equal(component.canApply(), false);

    component.show(FINDING, { kind: ESecurityActionKind.SKIP, label: 'Skip', params: {} }, async () => true);
    assert.deepEqual(component.missingFields, []);
});

test('a collection whose rows hang on rows persons own : the column linking to them, and the way to them', () => {
    const { component } = dialog();
    const items = { ...FINDING, target: { collectionName: 'order_items', databaseName: 'shop' } };
    const way = [
        { instance: 'mongodb', database: 'shop', collection: 'orders', by: 'customer_id', key: '_id' },
        { instance: 'mongodb', database: 'shop', collection: 'order_items', by: 'order_id', key: '_id' },
    ];
    component.show(items, rowScope({ ownerColumn: 'item_id', through: way, hookName: 'Row scope - item_notes' }), async () => true);
    assert.equal(component.parentTable, 'order_items');
    assert.equal(component.throughLabel, 'orders (customer_id) → order_items (order_id)');
    assert.equal(component.ownerColumnLabel, 'Column linking to "order_items"');
    assert.match(component.ownerColumnHelp, /^The column of "order_items" which holds the key of a row of "order_items"/);
    assert.match(component.identityHelp, /holds the same value as "customer_id" of "orders"\.$/);
    // The way goes back to the backend as it came : the hook is written from it.
    assert.deepEqual(component.params.through, way);
    component.params.ownerColumn = '';
    assert.deepEqual(component.missingFields, ['Link column']);
    assert.equal(component.footTodo, 'Fill in : Link column');
    assert.equal(component.canApply(), false);
    // Without a way : the owner column, as before.
    component.show(FINDING, rowScope(), async () => true);
    assert.deepEqual(component.through, []);
    assert.equal(component.ownerColumnLabel, 'Owner column');
    assert.match(component.identityHelp, /the same value as the owner column\.$/);
});

test('the help of the language says why it is the one shown', () => {
    const { component } = dialog();
    component.show(FINDING, rowScope(), async () => true);
    assert.match(component.languageHelp, /^No hook runs for "customers" yet/);
    component.show(FINDING, rowScope({ languageLocked: true, codeLanguage: 'javascript' }), async () => true);
    assert.match(component.languageHelp, /^The hooks which run for "customers" are written in JavaScript \/ TypeScript/);
});

function namesOf(nodes) {
    const read = new Set();
    const declared = new Set(['$event', '$implicit']);
    const seen = new Set();
    const visit = (value) => {
        if (!value || typeof value !== 'object' || seen.has(value)) return;
        seen.add(value);
        if (Array.isArray(value)) return value.forEach(visit);
        const kind = value.constructor?.name;
        if (kind === 'Variable' || kind === 'Reference') declared.add(value.name);
        const receiver = value.receiver?.constructor?.name;
        if ((receiver === 'ImplicitReceiver' || receiver === 'ThisReceiver') && typeof value.name === 'string'
            && /^(PropertyRead|SafePropertyRead|PropertyWrite|Call|SafeCall)$/.test(kind)) read.add(value.name);
        for (const key of Object.keys(value)) {
            if (/^(sourceSpan|span|keySpan|valueSpan|startSourceSpan|endSourceSpan|nameSpan)$/.test(key)) continue;
            visit(value[key]);
        }
    };
    visit(nodes);
    return { read, declared };
}

test('the template : every name it reads is the component\'s or its own', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const parsed = parseTemplate(fs.readFileSync(TEMPLATE, 'utf8'), TEMPLATE, { preserveWhitespaces: false });
    assert.deepEqual(parsed.errors || [], []);
    const { read, declared } = namesOf(parsed.nodes);
    const { component } = dialog();
    const unknown = [...read].filter(name => !declared.has(name) && !(name in component));
    assert.deepEqual(unknown, [], 'names the component does not have');
    for (const name of ['tabIndex', 'fills', 'actionIcon', 'footTodo', 'missingFields', 'languageHelp', 'pickMode', 'toggleAllGrants']) assert.ok(read.has(name), `the template uses ${name}`);
});

/** The html between two markers of the template. */
function block(html, from, to) {
    const start = html.indexOf(from);
    const end = html.indexOf(to, start);
    assert.ok(start >= 0 && end > start, `${from} … ${to}`);
    return html.slice(start, end);
}

const ROW_SCOPE_END = '<!-- The change of the code';

test('the template : the settings on one tab, the code and its language on the other', () => {
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    const rowScope = block(html, '<!-- ADD_ROW_SCOPE_HOOK', ROW_SCOPE_END);
    // the tabs of the dialogs : the p-tabView of the kit, the one of the custom APIs and hooks
    assert.match(rowScope, /<p-tabView class="dlg-tabs[^"]*"[^>]*\[\(activeIndex\)\]="tabIndex"/);
    assert.equal((rowScope.match(/<p-tabPanel>/g) || []).length, 2);
    assert.equal((rowScope.match(/<ng-template pTemplate="header">/g) || []).length, 2, 'each tab has an icon and its state in its header');
    assert.ok(!/class="fx-tabs?"[^>]*role="tablist"/.test(html), 'no tab strip of its own');
    // the two tabs, found by the videos and the UI tests by their data-tab
    assert.match(rowScope, /class="fx-tab"[^>]*data-tab="settings"/);
    assert.match(rowScope, /class="fx-tab"[^>]*data-tab="code"/);
    const settings = block(rowScope, 'data-pane="settings"', 'data-pane="code"');
    const code = rowScope.slice(rowScope.indexOf('data-pane="code"'));
    for (const field of ['ariaLabel="Owner column"', 'ariaLabel="Identity of the person in the token"', 'aria-label="Hook name"', 'ariaLabel="Level"', 'p-multiSelect', 'stampOwnerOnWrites', 'denyUnscopableApis', 'guardInternalCalls']) {
        assert.ok(settings.includes(field), `${field} is on the Settings tab`);
        assert.ok(!code.includes(field), `${field} is not on the Code tab`);
    }
    for (const part of ['ariaLabel="Language"', 'app-monaco-editor', 'fx-editor', 'readTpl', 'regenerate()']) {
        assert.ok(code.includes(part), `${part} is on the Code tab`);
        assert.ok(!settings.includes(part), `${part} is not on the Settings tab`);
    }
    // the settings read top to bottom : a titled section per question, one field a row (label left, control right)
    for (const section of ['owner', 'hook', 'behaviour']) assert.ok(settings.includes(`data-section="${section}"`), section);
    assert.equal((settings.match(/class="dlg-row"/g) || []).length, 6, 'owner column, identity, name, level, groups : a row each ; the way to the rows of the person when there is one');
    assert.match(settings, /<div class="dlg-row" \*ngIf="through.length" data-row="through">/);
    assert.equal((settings.match(/<p-inputSwitch /g) || []).length, 3, 'the behaviours are switches');
    assert.ok(!settings.includes('fx-grid'), 'no grid of columns');
    // a help icon inside the label of a switch does not flip the switch
    for (const opt of settings.match(/<label class="dlg-opt"[\s\S]*?<\/label>/g)) assert.match(opt, /fx-help[^>]*\(click\)="\$event.preventDefault\(\)"/);
    // the code tab : the language, the state of the code and what the report reads on the tool strip of the kit,
    // the editor under it takes the rest of the tab
    assert.match(code, /class="dlg-bar fx-code-head"[\s\S]*ariaLabel="Language"[\s\S]*class="fx-state[\s\S]*class="fx-code-read"[\s\S]*readTpl/);
    assert.match(rowScope, /class="dlg-grow[^"]*" data-pane="code"/);
    assert.match(code, /class="dlg-editor fx-editor"/);
    // a hidden tab keeps its size (no *ngIf, no display none) : Monaco measures its font in it
    assert.ok(!/data-pane="code"[^>]*\*ngIf/.test(rowScope));
    // the description of the action is behind a help icon of the headline, never a banner
    assert.ok(!html.includes('fx-desc'), 'no banner of the description');
    assert.match(settings, /class="dlg-hero"[\s\S]*?\[pTooltip\]="action.description"/);
});

test('the template : every dialog is drawn with the kit of the dialogs', () => {
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    assert.match(html, /<div class="modal-dialog" \[ngClass\]="fills \? 'modal-full dlg-fill' : 'modal-lg'"/);
    assert.match(html, /<div class="modal-body dlg-body">/);
    assert.match(html, /<div class="modal-footer">\s*<div class="dlg-foot-side">[\s\S]*footTodo/);
    // a form dialog says what it is about first : the finding, where, how grave
    assert.match(html, /<div class="dlg-hero fx-hero" \*ngIf="!fills">[\s\S]*?severityLabel/);
    // no control of the browser, no caption of its own : the kit and PrimeNG
    assert.ok(!/type="(radio|checkbox)"/.test(html), 'no native radio or checkbox');
    assert.ok(!/class="fx-(label|row|option|warn|flag code|grants?"|desc|hint)"/.test(html), 'no caption or row of its own');
    // REPLACE_HOOK_CODE : its fields on the band above the code ; the code before and after in a frame
    const change = block(html, ROW_SCOPE_END, '<!-- What the report reads');
    assert.match(change, /class="dlg-strip fx-strip"[\s\S]*ariaLabel="Owner column"[\s\S]*ariaLabel="Identity of the person in the token"/);
    assert.equal((change.match(/<p-inputSwitch /g) || []).length, 3, 'the behaviours are switches, as on the Settings tab');
    assert.match(change, /class="dlg-frame dlg-grow fx-diff"[\s\S]*class="dlg-frame__head fx-what"[\s\S]*class="dlg-sides fx-sides"[\s\S]*class="dlg-editor fx-editor diff"/);
    assert.match(change, /class="dlg-empty dlg-empty--center fx-refused"/);
    // The settings a person answers for : a band above the change each, the same controls
    for (const [marker, control] of [['data-section="columns"', '<p-multiSelect'], ['data-section="public"', '<p-dropdown']]) {
        assert.match(change, new RegExp(`class="dlg-strip fx-strip"[^>]*${marker}[\\s\\S]*${control}`), marker);
    }
    // NARROW_GROUP : the two ways are tiles ; REVOKE_GRANT : a framed list with one link for all
    const narrow = block(html, '<!-- NARROW_GROUP -->', '<!-- REVOKE_GRANT -->');
    assert.match(narrow, /class="dlg-tiles fx-modes" role="radiogroup"/);
    assert.equal((narrow.match(/class="dlg-tile" role="radio"/g) || []).length, 2);
    const revoke = block(html, '<!-- REVOKE_GRANT -->', '<!-- ACTIVATE_HOOK -->');
    assert.match(revoke, /class="dlg-frame fx-grants"[\s\S]*class="dlg-frame__head"[\s\S]*toggleAllGrants\(\)[\s\S]*class="dlg-list"[\s\S]*class="dlg-item fx-grant"[^>]*role="checkbox"/);
    // REQUIRE_PERSON_TOKEN : label left, control right
    const person = block(html, '<!-- REQUIRE_PERSON_TOKEN -->', '<!-- NARROW_GROUP -->');
    assert.match(person, /class="dlg-form dlg-form--wide"[\s\S]*class="dlg-row"[\s\S]*class="dlg-label"[\s\S]*<p-multiSelect/);
});

test('the template : the help of a field is behind a help icon, in the row scoping hook and in a skip', () => {
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    const rowScope = block(html, '<!-- ADD_ROW_SCOPE_HOOK', ROW_SCOPE_END);
    const skip = block(html, '<!-- SKIP -->', '<div class="dlg-note dlg-note--bad"');
    for (const [name, part] of [['row scope', rowScope], ['skip', skip]]) {
        assert.ok(!part.includes('fx-hint'), `${name} : no help text under a field`);
        assert.ok(!part.includes('dlg-hint'), `${name} : no help text under a field`);
        assert.ok(!part.includes('fx-label-note">(empty'), `${name} : no note in a label`);
        const icons = part.match(/<i class="far fa-question-circle fx-help[^>]*>/g) || [];
        assert.ok(icons.length > 0, `${name} : help icons`);
        for (const icon of icons) {
            assert.match(icon, /pTooltip/, `${name} : the help is read on hover`);
            assert.match(icon, /tabindex="0"/, `${name} : and with the keyboard`);
            assert.match(icon, /aria-label="/, `${name} : and by a screen reader`);
        }
    }
    assert.equal((rowScope.match(/fx-help/g) || []).length, 11, 'the action, 5 fields, the way to the rows of the person, 3 behaviours, language');
    assert.ok(!skip.includes('dlg-note'), 'the note of git is in the help of the reason');
    assert.match(skip, /actions\.yaml/);
});
