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
    new Function('module', 'exports', 'require', 'localStorage', 'window', outputText)(module, module.exports, ask, { getItem: () => null, setItem() {} }, {});
    return module.exports;
}

const { SecurityReportPageC } = load(COMPONENT);
const { ESecurityCategory, ESecurityFindingStatus, ESecuritySeverity } = load(path.join(ROOT, 'src/app/enums/shared/security/ESecurityReport'));
const { CRITICAL, HIGH, MEDIUM, LOW, INFO } = ESecuritySeverity;

let n = 0;
const finding = (severity, category, status = ESecurityFindingStatus.OPEN, title = `finding ${++n}`) => ({
    key: `K${n}`, type: 'T', title, severity, category, status, target: { groupName: 'Default' }, description: '', actions: [],
});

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
