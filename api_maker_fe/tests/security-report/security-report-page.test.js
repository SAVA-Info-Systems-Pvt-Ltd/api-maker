/* eslint-disable */
// APIs Security Report, the page (security-report-page) : it opens on its overview (score, severities, the six
// categories, the findings to fix first) ; a severity, a category, a finding or "Findings" opens the list of findings
// with the summary folded above it ; a link to a finding opens the list on it.
//
//   node --test tests/
//
// The component is the real one, its TypeScript transpiled here. Angular, the router and the backend are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const DIR = path.join(ROOT, 'src/app/modules/permissions/security-report');
const COMPONENT = path.join(DIR, 'security-report-page/security-report-page.c');

const decorator = () => () => undefined;
const STAND_INS = [
    [/^@angular\/core$/, {
        Component: () => target => target, Input: decorator, Output: decorator, ViewChild: decorator,
        ChangeDetectionStrategy: { OnPush: 0, Default: 1 }, ChangeDetectorRef: class {}, ElementRef: class {},
    }],
    [/^@angular\/router$/, { Router: class {} }],
    [/^primeng\/api$/, { ConfirmationService: class {} }],
    [/^rxjs$/, { Subscription: class {} }],
    [/services\/(general-c|notification-c|auth-c|event-center-c|navigation-c)\.s$/, {}],
    [/utils\/confirm-message$/, { cmLabel: s => s, cmText: s => s, confirmMessage: o => o }],
    [/security-fix-dialog\.c$/, { SecurityFixDialogC: class {} }],
    [/services\/security-(print|report)\.s$/, {}],
    [/git-folder-names$/, { gitKindFolder: () => 'api_security_report' }],
];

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
        const standIn = STAND_INS.find(([pattern]) => pattern.test(id));
        if (standIn) return standIn[1];
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : path.join(ROOT, id);
        if (fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', 'localStorage', 'window', outputText)(module, module.exports, ask, { getItem: () => null, setItem() {} }, { open() {} });
    return module.exports;
}

const { SecurityReportPageC } = load(COMPONENT);
const { ESecurityActionKind, ESecurityCategory, ESecurityFindingStatus, ESecuritySeverity } = load(path.join(ROOT, 'src/app/enums/shared/security/ESecurityReport'));
const { CRITICAL, HIGH, MEDIUM, LOW, INFO } = ESecuritySeverity;

let n = 0;
const finding = (severity, category, status = ESecurityFindingStatus.OPEN, title = undefined) => {
    const number = ++n;
    return { key: `K${number}`, type: 'T', title: title || `finding ${number}`, severity, category, status, target: { groupName: 'Default' }, description: '', actions: [] };
};

function report(findings) {
    const open = findings.filter(f => f.status === ESecurityFindingStatus.OPEN);
    const counts = { CRITICAL: 0, HIGH: 0, MEDIUM: 0, LOW: 0, INFO: 0 };
    for (const f of open) counts[f.severity]++;
    return {
        findings,
        summary: {
            score: 40, grade: 'D', counts, open: open.length, total: findings.length,
            skipped: findings.filter(f => f.status === ESecurityFindingStatus.SKIPPED).length,
            fixed: findings.filter(f => f.status === ESecurityFindingStatus.FIXED).length,
        },
        scope: { instances: [], collections: 3, groups: 1, hooksAnalyzed: 0, warnings: [] },
        history: [],
        settings: { includeLiveCatalog: false, autoScan: true },
    };
}

/** The page with a stored report and the address of the browser (its query parameters). */
async function page(stored, query = {}) {
    const navigations = [];
    const address = { ...query };
    const navigationCS = {
        getQueryParam: (key) => address[key] ?? null,
        setQueryParam: async (key, value) => { navigations.push({ [key]: value }); address[key] = value; },
        setQueryParams: async (params) => { navigations.push(params); Object.assign(address, params); },
    };
    const securityReportS = { getReport: async () => ({ data: stored }), autoScanStatus: async () => ({ data: null }) };
    const component = new SecurityReportPageC(
        securityReportS, {}, { setNewTitle() {} }, {}, navigationCS, {}, { dataChangedInDatabase: { subscribe: () => ({ unsubscribe() {} }) } },
        {}, {}, { detectChanges() {} }, { nativeElement: { querySelectorAll: () => [] } },
    );
    await component.ngOnInit();
    component.ngOnDestroy();
    return { component, navigations, address };
}

const FINDINGS = () => [
    finding(MEDIUM, ESecurityCategory.ROW_GATE, undefined, 'b row medium'),
    finding(HIGH, ESecurityCategory.ROW_GATE, undefined, 'a row high'),
    finding(CRITICAL, ESecurityCategory.API_GATE, undefined, 'api critical'),
    finding(LOW, ESecurityCategory.API_GATE, undefined, 'api low'),
    finding(MEDIUM, ESecurityCategory.API_GATE, undefined, 'api medium'),
    finding(HIGH, ESecurityCategory.API_GATE, undefined, 'api high'),
    finding(INFO, ESecurityCategory.HYGIENE, ESecurityFindingStatus.SKIPPED, 'hygiene skipped'),
    finding(CRITICAL, ESecurityCategory.CODE, ESecurityFindingStatus.FIXED, 'code fixed'),
];

test('the page opens on the overview, and writes nothing in the address', async () => {
    const { component, navigations } = await page(report(FINDINGS()));
    assert.equal(component.view, 'overview');
    assert.deepEqual(navigations, [], 'the overview has no selection to put in the address');
});

test('a link to a finding, or am_security_view=findings, opens the findings', async () => {
    const stored = report(FINDINGS());
    const linked = await page(stored, { am_security_finding: stored.findings[1].key });
    assert.equal(linked.component.view, 'findings');
    assert.equal(linked.component.selected.key, stored.findings[1].key);
    const list = await page(stored, { am_security_view: 'findings' });
    assert.equal(list.component.view, 'findings');
    assert.equal(list.component.selected.title, 'api critical', 'the worst finding is selected first');
    assert.equal(list.component.summaryOpen, false, 'the summary starts folded');
});

test('without a report the page stays on the overview, with the six questions of the scan', async () => {
    const { component } = await page(null, { am_security_view: 'findings' });
    assert.equal(component.view, 'overview');
    assert.equal(component.categoryCards.length, 6);
    assert.ok(component.categoryCards.every(c => c.open === 0));
});

test('the overview counts the open findings of every category, with their worst severity', async () => {
    const { component } = await page(report(FINDINGS()));
    const card = key => component.categoryCards.find(c => c.key === key);
    assert.deepEqual([card(ESecurityCategory.API_GATE).open, card(ESecurityCategory.API_GATE).worst, card(ESecurityCategory.API_GATE).total], [4, CRITICAL, 4]);
    assert.deepEqual([card(ESecurityCategory.ROW_GATE).open, card(ESecurityCategory.ROW_GATE).worst], [2, HIGH]);
    assert.deepEqual(card(ESecurityCategory.ROW_GATE).segments, [{ severity: HIGH, count: 1 }, { severity: MEDIUM, count: 1 }]);
    assert.deepEqual([card(ESecurityCategory.CODE).open, card(ESecurityCategory.CODE).total], [0, 1], 'a fixed finding is not open');
    assert.deepEqual([card(ESecurityCategory.PUBLIC_ACCESS).open, card(ESecurityCategory.PUBLIC_ACCESS).total], [0, 0]);
});

test('the button of the overview reviews the open findings of the worst severity', async () => {
    const { component } = await page(report(FINDINGS()));
    assert.equal(component.worstOpen, CRITICAL);
    assert.equal(component.ctaLabel(), 'the critical finding');
    component.reviewWorst();
    assert.equal(component.view, 'findings');
    assert.equal(component.severityFilter, CRITICAL);
    assert.deepEqual(component.groups.flatMap(g => g.rows.map(r => r.finding.title)), ['api critical'], 'a fixed critical finding is not open');
});

test('a severity of the overview opens its findings, in one navigation which keeps the view in the address', async () => {
    const { component, navigations, address } = await page(report(FINDINGS()));
    component.summaryOpen = true;
    component.showFindings({ severity: HIGH });
    assert.equal(component.view, 'findings');
    assert.equal(component.summaryOpen, false, 'the summary is folded on the findings');
    assert.equal(component.severityFilter, HIGH);
    assert.equal(component.statusFilter, 'OPEN');
    // two groups as bad as each other : the order of the categories (SECURITY_CATEGORIES : API gate, then Row gate)
    assert.deepEqual(component.groups.flatMap(g => g.rows.map(r => r.finding.title)), ['api high', 'a row high']);
    assert.equal(navigations.length, 1, 'one navigation : a second one would merge into the old address and lose the view');
    assert.deepEqual(address, { am_security_view: 'findings', am_security_finding: component.selected.key });
});

test('a category opens its findings ; a category without an open finding shows its skipped and fixed ones', async () => {
    const { component } = await page(report(FINDINGS()));
    component.showFindings({ category: ESecurityCategory.ROW_GATE });
    assert.equal(component.categoryFilter, ESecurityCategory.ROW_GATE);
    assert.equal(component.visibleCount, 2);
    component.showOverview();
    component.showFindings({ category: ESecurityCategory.CODE });
    assert.equal(component.statusFilter, 'ALL');
    assert.deepEqual(component.groups.flatMap(g => g.rows.map(r => r.finding.title)), ['code fixed']);
});

test('a finding of the overview opens selected, in the tab of its status', async () => {
    const stored = report(FINDINGS());
    const { component, address } = await page(stored);
    component.severityFilter = LOW;
    component.showFindings({ finding: stored.findings[1] });
    assert.equal(component.selected.title, 'a row high');
    assert.equal(component.severityFilter, null, 'the filters of before are cleared');
    assert.equal(address.am_security_finding, stored.findings[1].key);
});

test('"Findings" keeps the filters ; "Overview" takes the view and the finding out of the address', async () => {
    const { component, address } = await page(report(FINDINGS()));
    component.showFindings({ severity: MEDIUM });
    component.showOverview();
    assert.equal(component.view, 'overview');
    assert.deepEqual(address, { am_security_view: null, am_security_finding: null });
    component.showFindings();
    assert.equal(component.severityFilter, MEDIUM, 'the tab goes back to the list as it was');
    component.showFindings({ all: true });
    assert.equal(component.severityFilter, null);
    assert.equal(component.visibleCount, 6);
});

test('the groups of the list start with the category of the worst finding', async () => {
    const { component } = await page(report(FINDINGS()), { am_security_view: 'findings' });
    assert.deepEqual(component.groups.map(g => g.key), [ESecurityCategory.API_GATE, ESecurityCategory.ROW_GATE]);
});

const titles = (rows) => rows.map(r => r.finding.title);

/** A report where two findings go with a third one, and one with a finding which is fixed already. */
function linked() {
    const findings = [
        finding(HIGH, ESecurityCategory.API_GATE, undefined, 'a grant'),
        finding(HIGH, ESecurityCategory.ROW_GATE, undefined, 'rows of orders'),
        finding(MEDIUM, ESecurityCategory.ROW_GATE, undefined, 'writes of orders'),
        finding(LOW, ESecurityCategory.CODE, undefined, 'code of orders'),
        finding(MEDIUM, ESecurityCategory.CODE, undefined, 'left alone'),
        finding(HIGH, ESecurityCategory.CODE, ESecurityFindingStatus.FIXED, 'a fixed cause'),
    ];
    const cause = (of) => ({ key: of.key, title: of.title });
    findings[1].closes = 2;
    findings[2].cause = cause(findings[1]);
    findings[3].cause = cause(findings[1]);
    findings[4].cause = cause(findings[5]);
    return report(findings);
}

test('a finding which goes with another one is listed under it, whatever its category', async () => {
    const stored = linked();
    const { component } = await page(stored, { am_security_view: 'findings' });
    assert.deepEqual(component.groups.map(g => [g.key, titles(g.rows)]), [
        [ESecurityCategory.API_GATE, ['a grant']],
        [ESecurityCategory.ROW_GATE, ['rows of orders']],
        [ESecurityCategory.CODE, ['left alone']],
    ], 'one whose cause is not in the list stands on its own');
    const [orders] = component.groups[1].rows;
    assert.deepEqual(titles(orders.below), ['writes of orders', 'code of orders']);
    assert.equal(component.visibleCount, 5, 'every finding is counted, folded or not');
    assert.deepEqual(component.groups.map(g => g.count), [1, 3, 1], 'also on the group it is listed in');
    // folded at first, one click lists them
    assert.ok(!component.unfolded[orders.finding.key]);
    let stopped = 0;
    component.toggleBelow(orders, { stopPropagation: () => { stopped++; } });
    assert.equal(component.unfolded[orders.finding.key], true);
    assert.equal(stopped, 1, 'the row itself is not selected by the click');
    component.toggleBelow(orders);
    assert.equal(component.unfolded[orders.finding.key], false);
});

test('a link to a finding which is folded unfolds the one it goes with', async () => {
    const stored = linked();
    const { component } = await page(stored, { am_security_finding: stored.findings[3].key });
    assert.equal(component.selected.title, 'code of orders');
    assert.equal(component.unfolded[stored.findings[1].key], true);
    // from the detail of one finding to the one it goes with, and from the overview
    component.showByKey(stored.findings[1].key);
    assert.equal(component.selected.title, 'rows of orders');
    component.showByKey('not in the report');
    assert.equal(component.selected.title, 'rows of orders');
});

test('of findings as bad as each other the one whose fix closes the most comes first', async () => {
    const findings = [finding(HIGH, ESecurityCategory.API_GATE, undefined, 'a'), finding(HIGH, ESecurityCategory.API_GATE, undefined, 'b'), finding(HIGH, ESecurityCategory.API_GATE, undefined, 'c')];
    findings[2].closes = 9;
    const { component } = await page(report(findings), { am_security_view: 'findings' });
    assert.deepEqual(titles(component.groups[0].rows), ['c', 'a', 'b']);
    assert.equal(component.selected.title, 'c');
});

test('a search or a severity which leaves the cause out lists the finding on its own', async () => {
    const { component } = await page(linked(), { am_security_view: 'findings' });
    component.showFindings({ severity: LOW });
    assert.deepEqual(component.groups.map(g => titles(g.rows)), [['code of orders']]);
});

test('the overview says what was done since the scan which had the most', async () => {
    const stored = report(FINDINGS());
    const { component } = await page(stored);
    assert.equal(component.progressLine(), '', 'a first scan has nothing to compare with');
    stored.summary.progress = { from: new Date('2026-12-01T10:00:00Z'), open: 99, fixed: 41, counts: { CRITICAL: 26, HIGH: 2, MEDIUM: 1, LOW: 1, INFO: 0 } };
    assert.equal(component.progressLine(), '41 of 99 fixed · 26 → 1 critical', 'the high ones are as many as before');
    stored.summary.progress.fixed = 0;
    assert.equal(component.progressLine(), '');
});

test('a link opens the page of the finding, or the one of the item it names', async () => {
    const one = finding(HIGH, ESecurityCategory.CODE, undefined, 'code of orders');
    one.target = { customApiName: 'Save order', pageRoute: '/api-info/custom-api', pageQuery: { custom_api: 'c1' } };
    const OPEN = ESecurityActionKind.OPEN_PAGE;
    one.actions = [
        { kind: OPEN, label: 'Open the code', description: '/api-info/custom-api' },
        { kind: OPEN, label: 'Open the utility class', description: '/api-info/utility-class', params: { pageQuery: { utility_class: 'u7' } } },
        { kind: OPEN, label: 'Open the auth providers', description: '/permissions/auth-providers' },
    ];
    const { component } = await page(report([one]), { am_security_view: 'findings' });
    const asked = [];
    component.router = { createUrlTree: ([route], { queryParams }) => ({ route, queryParams }), serializeUrl: (tree) => { asked.push(tree); return ''; } };
    for (const action of one.actions) component.onAction({ finding: one, action });
    component.openPage(one);
    assert.deepEqual(asked, [
        { route: '/api-info/custom-api', queryParams: { custom_api: 'c1' } },
        { route: '/api-info/utility-class', queryParams: { utility_class: 'u7' } },
        { route: '/permissions/auth-providers', queryParams: {} },
        { route: '/api-info/custom-api', queryParams: { custom_api: 'c1' } },
    ]);
});

test('the calls the scan did not follow are said', async () => {
    const stored = report(FINDINGS());
    stored.scope.codeNotFollowed = ['Orders.save, line 88 : hands g.req to a method nobody knows'];
    const { component } = await page(stored);
    assert.match(component.notFollowedTooltip(), /Look at them yourself :\nOrders\.save, line 88/);
    const html = fs.readFileSync(`${COMPONENT}.html`, 'utf8');
    assert.match(html, /\*ngIf="sc\.codeNotFollowed\?\.length" \[pTooltip\]="notFollowedTooltip\(\)"/);
});

test('a row names every database which has its finding', async () => {
    const one = finding(HIGH, ESecurityCategory.ROW_GATE, undefined, 'orders');
    one.target = { instanceName: 'mongo', databaseName: 'shop', collectionName: 'orders', alsoIn: ['shop_dev'] };
    const { component } = await page(report([one]), { am_security_view: 'findings' });
    assert.deepEqual([component.groups[0].rows[0].primary, component.groups[0].rows[0].secondary], ['orders', 'mongo / shop, shop_dev']);
});

test('what a database is for is said on the overview, without a finding', async () => {
    const stored = report(FINDINGS());
    const [shop, old] = stored.scope.databaseList = [
        { instanceName: 'mongo', databaseName: 'shop', tables: 12, reached: 12, purpose: 'production' },
        { instanceName: 'mongo', databaseName: 'shop_old', tables: 12, reached: 3 },
    ];
    const { component } = await page(stored);
    const asked = [];
    component.apply = async (request) => { asked.push(request); return false; };
    component.setPurpose(shop, 'production');
    assert.deepEqual(asked, [], 'it is that already');
    component.setPurpose(old, 'unused');
    assert.deepEqual(asked, [{ kind: 'SET_DATABASE_PURPOSE', params: { instanceName: 'mongo', databaseName: 'shop_old', databasePurpose: 'unused' } }]);
    await new Promise(resolve => { setTimeout(resolve, 0); });
    assert.notEqual(component.report.scope.databaseList[1], old, 'it was refused : the row is drawn again as it is saved');
    assert.match(component.purposeHint(shop), /^The real data/);
    assert.match(component.purposeHint(old), /^Say what the database is for/);
});

test('an action with nothing to choose and no code is asked once, the others open their dialog', async () => {
    const { component } = await page(report(FINDINGS()));
    const said = [];
    const opened = [];
    const applied = [];
    component.confirmationService = { confirm: (dialog) => said.push(dialog) };
    component.fixDialogC = { show: (_finding, action) => opened.push(action.kind) };
    component.apply = async (request) => { applied.push(request); return true; };
    const [of] = component.report.findings;
    const act = (kind, params = {}) => component.onAction({ finding: of, action: { kind, label: kind, params } });
    const once = [ESecurityActionKind.ADD_TOKEN_FIELD, ESecurityActionKind.ACTIVATE_HOOK, ESecurityActionKind.SET_HOOK_GROUPS, ESecurityActionKind.SET_COLUMN_RULES, ESecurityActionKind.DELETE_GROUP];
    for (const kind of once) act(kind, { groupId: 'g1' });
    assert.equal(said.length, once.length);
    assert.deepEqual(opened, []);
    assert.deepEqual(applied, [], 'nothing is done before it is confirmed');
    said[4].accept();
    assert.deepEqual(applied, [{ findingKey: of.key, kind: 'DELETE_GROUP', params: { groupId: 'g1' } }]);
    const dialogs = [ESecurityActionKind.SET_ROW_ACCESS, ESecurityActionKind.MARK_WRITABLE_COLUMNS, ESecurityActionKind.SET_SERVER_WRITES, ESecurityActionKind.SET_PUBLIC_ACCESS, ESecurityActionKind.MOVE_SECRET, ESecurityActionKind.NARROW_GROUP];
    for (const kind of dialogs) act(kind);
    assert.deepEqual(opened, dialogs);
    assert.equal(said.length, once.length);
});

test('the template names only what the component has', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const html = fs.readFileSync(`${COMPONENT}.html`, 'utf8');
    const parsed = parseTemplate(html, `${COMPONENT}.html`, { preserveWhitespaces: false });
    assert.deepEqual(parsed.errors || [], []);
    const component = Object.getOwnPropertyNames(SecurityReportPageC.prototype);
    for (const name of [...html.matchAll(/\(click\)="(?:\$event\.stopPropagation\(\); )?([a-zA-Z]+)\(/g)].map(m => m[1])) {
        assert.ok(component.includes(name), `the template calls ${name}(), which the component does not have`);
    }
});
