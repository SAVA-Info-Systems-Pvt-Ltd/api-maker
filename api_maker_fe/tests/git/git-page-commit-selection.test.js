/* eslint-disable */
// The changes of the Git page are ticked : a commit carries the changes ticked (backend : `commitFiles` of
// `commit-changes-to-branch`, `crates/am-core/src/git/status.rs`), "Revert selected" puts the same ones back, and one
// line above the commit message says what the commit carries. A new status ticks every change except those of Auto
// Increments, which belong to one environment.
//
//   node --test tests/
//
// The TypeScript of the page is transpiled and run as it is : Angular and the services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/app/modules/utility/git/git-page/git-page.c');
const TEMPLATE = `${PAGE}.html`;

const decorator = () => () => undefined;
/** Whatever is asked of it : a module the page only names in types, or only uses on paths this test does not take. */
const anything = () => new Proxy(function () {}, { get: (target, key) => (key === '__esModule' ? false : anything()), apply: () => anything(), construct: () => anything() });
const STAND_INS = {
    '@angular/core': { Component: () => target => target, ViewChild: decorator, HostListener: decorator, ElementRef: class {} },
};
const moment = () => ({ format: () => '03:08 PM', fromNow: () => 'a moment ago', isValid: () => true });
const GLOBALS = { moment, navigator: { platform: 'MacIntel' } };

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
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : null;
        // The enums and the helpers the page works with are its own ; the services, the components and the big type
        // files only appear in types or on other paths.
        if (base && fs.existsSync(`${base}.ts`) && !/schema-types|\.c$|\.s$|-c\.s$|monaco/.test(base)) return load(base);
        return anything();
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const { GitPageC } = load(PAGE);

// ── the status of the screenshot of the page, with a change of Auto Increments ─────────────────────────────────────

const change = (filePathOriginal, gitStatus, gitSyncTypeMain, extra = {}) => ({
    filePathOriginal, filePath: filePathOriginal.replace(/^src\//, ''), gitStatus, gitSyncTypeMain, isRevertSupported: false, ...extra,
});
const M = 'modified, staged', A = 'added, staged', D = 'deleted, staged';

function status() {
    return [
        change('src/schemas/mongod_invent_order_items/mongod_invent_order_items.config.ts', M, 'Schemas', { itemObjectIdMain: 's1', isRevertSupported: true }),
        change('src/schemas/mongod_invent_orders/mongod_invent_orders.config.ts', M, 'Schemas', { itemObjectIdMain: 's2', isRevertSupported: true }),
        change('src/schemas/mongod_invent_products/mongod_invent_products.config.ts', M, 'Schemas', { itemObjectIdMain: 's3', isRevertSupported: true }),
        change('src/instance_api_settings/mongod_invent_customers/mongod_invent_customers.config.ts', D, 'Instance API settings'),
        change('src/instance_api_settings/mongod_invent_customers/mongod_invent_customers.yaml', D, 'Instance API settings', { isRevertSupported: true }),
        change('types/db-interfaces.d.ts', A, 'db-interfaces.d.ts'),
        change('src/api_users/Default/Default.yaml', M, 'API users', { itemObjectIdMain: 'u1', isRevertSupported: true }),
        change('src/security_report/actions.yaml', M, 'API Security Report'),
        change('src/security_report/report.md', M, 'API Security Report'),
        change('src/security_report/report.yaml', M, 'API Security Report'),
        change('src/auto_increments/am-security-test.yaml', M, 'Auto Increments'),
    ];
}

/** The page on the working branch `branch`, with services which note what they are asked. */
function page(branch = 'am-security-test') {
    const asked = { commits: [], reverts: [], confirms: [], warnings: [], infos: [], successes: [] };
    const gitS = {
        getGitStatus: async () => status(),
        commitChangesToBranch: async (...args) => { asked.commits.push(args); return { ok: true }; },
        revertGitChanges: async (items) => { asked.reverts.push(items); return []; },
    };
    const ns = {
        showWarning: m => asked.warnings.push(m), showInfo: m => asked.infos.push(m), showSuccess: m => asked.successes.push(m),
        showErrorFromResponse: (e) => { throw e; },
    };
    const confirmationService = { confirm: (options) => asked.confirms.push(options) };
    const pull = { isRunning: false, dismiss: () => undefined };
    const cs = { git: { revertConfirmation: file => `Revert ${file}?`, revertConfirmationAll: count => `Revert ${count} items?` } };
    const component = new GitPageC(pull, { gUser: {} }, {}, {}, {}, cs, {}, ns, confirmationService, gitS, {}, {});
    component.workingBranch = branch;
    return { component, asked };
}

async function withStatus(branch) {
    const made = page(branch);
    await made.component.loadStatus();
    return made;
}

const pathsOf = files => files.map(file => file.filePathOriginal);
const rowOf = (component, end) => component.groupedGitStatus.flatMap(group => group.rows).find(row => row.file.filePathOriginal.endsWith(end));

// ── what a new status ticks ─────────────────────────────────────────────────────────────────────────────────────

test('a new status ticks every change but the Auto Increments, and the line above the message says so', async () => {
    const { component } = await withStatus();
    assert.equal(component.changesCount, 11);
    assert.equal(component.selectedFiles.length, 10);
    assert.ok(!pathsOf(component.selectedFiles).some(p => p.includes('auto_increments')));
    assert.equal(component.autoIncrementsLeftOut, 1);
    assert.equal(component.commitCountLabel, 'Commits 10 of 11 changes');
    assert.deepEqual(component.commitParts.map(part => [part.label, part.count]), [
        ['Schemas', 3], ['Instance API settings', 2], ['db-interfaces.d.ts', 1], ['API users', 1], ['API Security Report', 3],
    ]);
    assert.equal(component.commitSummaryTitle,
        'Commits 10 of 11 changes : Schemas 3 · Instance API settings 2 · db-interfaces.d.ts 1 · API users 1 · API Security Report 3 · Auto Increments left out : they belong to one environment');
    // The checkboxes : the kinds of items and the items all ticked, Auto Increments not, the filter bar partly.
    const group = type => component.groupedGitStatus.find(g => g.type === type);
    assert.deepEqual([group('Schemas').allSelected, group('Auto Increments').allSelected, group('Auto Increments').someSelected], [true, false, false]);
    assert.ok(group('Schemas').subGroups.every(sub => sub.allSelected));
    assert.deepEqual([component.allListedSelected, component.someListedSelected], [false, true]);
    // Every change has a checkbox now, the ones which can not be reverted too : 5 of the 10 ticked can be reverted.
    assert.equal(component.selectedRevertable.length, 5);
    assert.equal(component.revertTooltip, 'Put the 5 selected items back to their version in Git · 5 other selected changes can not be reverted from here');
});

test('every change of a status which has no Auto Increments is ticked', async () => {
    const { component } = page();
    component.gitS.getGitStatus = async () => status().filter(file => file.gitSyncTypeMain !== 'Auto Increments');
    await component.loadStatus();
    assert.equal(component.commitCountLabel, 'Commits all 10 changes');
    assert.equal(component.autoIncrementsLeftOut, 0);
    assert.deepEqual([component.allListedSelected, component.someListedSelected], [true, false]);
    assert.ok(!component.commitSummaryTitle.includes('Auto Increments'));
});

// ── ticking ─────────────────────────────────────────────────────────────────────────────────────────────────────

test('a row, an item, a kind of item and every listed change are ticked and unticked', async () => {
    const { component } = await withStatus();
    const schemas = component.groupedGitStatus.find(g => g.type === 'Schemas');

    component.toggleRowSelection(rowOf(component, 'Default.yaml'));
    assert.equal(component.selectedFiles.length, 9);
    assert.ok(!component.commitParts.some(part => part.label === 'API users'), 'a kind with nothing ticked leaves the line');

    component.toggleSubSelection(schemas.subGroups[0]);
    assert.deepEqual([schemas.allSelected, schemas.someSelected], [false, true]);
    assert.equal(component.commitParts.find(part => part.label === 'Schemas').count, 2);

    component.toggleGroupSelection(schemas, { stopPropagation: () => undefined });
    assert.deepEqual([schemas.allSelected, schemas.someSelected], [true, false], 'a kind partly ticked is ticked whole');

    component.toggleListedSelection();
    assert.equal(component.selectedFiles.length, 11, 'every listed change, Auto Increments too');
    assert.equal(component.commitCountLabel, 'Commits all 11 changes');
    component.toggleListedSelection();
    assert.equal(component.selectedFiles.length, 0);
    assert.equal(component.selectedRevertable.length, 0);
    assert.equal(component.commitSummaryTitle, '');
});

test('a filter hides changes, it does not untick them ; the checkbox of the filter bar ticks the listed ones only', async () => {
    const { component } = await withStatus();
    component.setStatusFilter('DELETED');
    assert.equal(component.groupedGitStatus.flatMap(g => g.rows).length, 2);
    assert.equal(component.selectedFiles.length, 10, 'what is not listed stays ticked');
    component.toggleListedSelection();
    assert.equal(component.selectedFiles.length, 8);
    assert.ok(!pathsOf(component.selectedFiles).some(p => p.includes('instance_api_settings')));
    component.clearFileFilter();
    assert.equal(component.groupedGitStatus.find(g => g.type === 'Instance API settings').allSelected, false);
});

// ── commit, revert ──────────────────────────────────────────────────────────────────────────────────────────────

test('the commit carries the ticked changes : their paths go to the server, every part is written', async () => {
    const { component, asked } = await withStatus();
    component.toggleRowSelection(rowOf(component, 'Default.yaml'));
    component.commitMessage = '  Order schemas  ';
    component.confirmCommit();
    assert.equal(asked.confirms.length, 1);
    const confirm = asked.confirms[0];
    assert.match(confirm.message, /the 9 selected changes to the branch/);
    assert.match(confirm.message, /The changes which are not ticked stay out of the commit/);
    await confirm.accept();
    assert.equal(asked.commits.length, 1);
    const [message, items, files] = asked.commits[0];
    assert.equal(message, 'Order schemas');
    assert.deepEqual(items, [], 'every part is written : the files say what goes in');
    assert.deepEqual(files.sort(), pathsOf(status()).filter(p => !p.includes('auto_increments') && !p.endsWith('Default.yaml')).sort());
    assert.deepEqual(asked.successes, ["9 changes are committed to branch 'am-security-test'."]);
    assert.equal(component.commitMessage, '');
    assert.equal(component.selectedFiles.length, 10, 'the status is read again, with its own ticks');
});

test('every change ticked : the question says so ; Auto Increments ticked away from an environment branch : a note', async () => {
    const { component, asked } = await withStatus();
    component.toggleListedSelection();
    component.commitMessage = 'all';
    component.confirmCommit();
    assert.match(asked.confirms[0].message, /every change \(11\) to the branch/);
    assert.doesNotMatch(asked.confirms[0].message, /not ticked/);
    assert.deepEqual(asked.infos, ['Commit of [Auto Increments] is only recommended in [dev, qa, uat, prod] environments.']);

    const onDev = await withStatus('dev');
    onDev.component.toggleListedSelection();
    onDev.component.commitMessage = 'all';
    onDev.component.confirmCommit();
    assert.deepEqual(onDev.asked.infos, []);
});

test('nothing is committed without a message, or without a tick', async () => {
    const { component, asked } = await withStatus();
    component.confirmCommit();
    assert.deepEqual(asked.warnings, ['Please provide commit message.']);
    component.commitMessage = 'x';
    component.toggleListedSelection();
    component.toggleListedSelection();
    component.confirmCommit();
    assert.deepEqual(asked.warnings.slice(1), ['Tick the changes to commit.']);
    assert.equal(asked.confirms.length, 0);

    const fresh = page();
    fresh.component.commitMessage = 'x';
    fresh.component.confirmCommit();
    assert.deepEqual(fresh.asked.warnings, ['Check the status, then tick the changes to commit.']);
});

test('"Revert selected" puts back the ticked changes which can be reverted, the others stay ticked', async () => {
    const { component, asked } = await withStatus();
    component.bulkRevert();
    assert.equal(asked.confirms[0].message, 'Revert 5 items?');
    await asked.confirms[0].accept();
    assert.deepEqual(pathsOf(asked.reverts[0]), pathsOf(status().filter(file => file.isRevertSupported)));
});

// ── the template ────────────────────────────────────────────────────────────────────────────────────────────────

/** Every name the expressions of a template read from the component, and every variable the template declares. */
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
            if (/^(sourceSpan|span|keySpan|valueSpan|startSourceSpan|endSourceSpan|nameSpan|handlerSpan)$/.test(key)) continue;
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
    const { component } = page();
    // `lastError` is declared without a value : a field of the class all the same.
    const unknown = [...read].filter(name => !declared.has(name) && !(name in component) && name !== 'lastError');
    assert.deepEqual(unknown, [], 'names the component does not have');
    for (const name of ['toggleListedSelection', 'toggleSubSelection', 'toggleGroupSelection', 'toggleRowSelection', 'selectedRevertable', 'commitCountLabel', 'commitParts', 'autoIncrementsLeftOut']) {
        assert.ok(read.has(name), `the template uses ${name}`);
    }
});

test('the template : no menu of kinds of items ; the line of what the commit carries is right above the message', () => {
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    for (const gone of ['What this commit carries', 'gt-scope', 'kinds of items']) assert.ok(!html.includes(gone), gone);
    const footer = html.slice(html.indexOf('<footer class="gt-commit">'), html.indexOf('</footer>'));
    const line = footer.indexOf('class="gt-commit-sum"');
    const message = footer.indexOf('<textarea #commitInput');
    assert.ok(line > 0 && line < message, 'the line comes before the message');
    // Every row has a checkbox, the ones which can not be reverted too ; the button commits only with something ticked.
    assert.match(html, /<input type="checkbox" \[attr\.aria-label\]="'Select ' \+ row\.path"/);
    assert.match(html, /gt-commit-btn" \(click\)="confirmCommit\(\)" \[disabled\]="isBusy \|\| !workingBranch \|\| !selectedFiles\.length"/);
    assert.match(html, /Revert \{\{ selectedRevertable\.length \}\} selected/);
});
