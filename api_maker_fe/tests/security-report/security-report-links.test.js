/* eslint-disable */
// APIs Security Report, how findings go together : the detail of a finding names the one it goes with and the ones its fix
// closes, the printed report says the same, and every kind of action the backend offers has its icon.
//
//   node --test tests/
//
// The components are the real ones, their TypeScript transpiled here. Angular and the services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const REPORT = path.join(ROOT, 'src/app/modules/permissions/security-report');

const decorator = () => () => undefined;
const same = () => target => target;
class EventEmitter {
    constructor() { this.seen = []; }
    emit(value) { this.seen.push(value); }
}
const STAND_INS = {
    '@angular/core': { Component: same, Injectable: same, Input: decorator, Output: decorator, ViewChild: decorator, EventEmitter, ChangeDetectionStrategy: { OnPush: 0 }, ChangeDetectorRef: class {} },
};
const anything = () => new Proxy(function () {}, { get: (target, key) => (key === '__esModule' ? false : anything()), apply: () => anything(), construct: () => anything() });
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
        if (base && fs.existsSync(`${base}.ts`) && !/monaco|-c\.s$/.test(base)) return load(base);
        return anything();
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { SecurityFindingDetailC } = load(path.join(REPORT, 'security-finding-detail/security-finding-detail.c'));
const { SecurityPrintS } = load(path.join(REPORT, 'services/security-print.s'));
const { securityActionIcon } = load(path.join(REPORT, 'security-report-labels'));
const { ESecurityActionKind, ESecurityFindingType, SECURITY_CODE_ACTIONS, SECURITY_CODE_RULES } = load(path.join(ROOT, 'src/app/enums/shared/security/ESecurityReport'));

const finding = (key, title, severity = 'HIGH', more = {}) => ({
    key, title, severity, type: 'ROW_SCOPE_MISSING', category: 'ROW_GATE', status: 'OPEN', target: { instanceName: 'mongo', databaseName: 'shop', collectionName: 'orders' },
    description: 'why', remediation: 'what', evidence: [], actions: [], ...more,
});

function linked(count) {
    const cause = finding('cause', 'Rows of orders are open', 'HIGH', { closes: count });
    const others = Array.from({ length: count }, (_, at) => finding(`k${at}`, `Goes along ${at}`, 'MEDIUM', { cause: { key: 'cause', title: cause.title } }));
    return { cause, others, report: { findings: [cause, ...others], scope: { warnings: [] }, history: [], summary: { score: 10, grade: 'F', gradeLabel: 'Poor', counts: { CRITICAL: 0, HIGH: 1, MEDIUM: count, LOW: 0, INFO: 0 }, open: count + 1, total: count + 1, fixed: 0, skipped: 0, byCategory: {} } } };
}

test('the detail names the findings its fix closes, the first of them', () => {
    const { cause, others, report } = linked(8);
    others[0].status = 'FIXED';
    const component = new SecurityFindingDetailC({}, {}, { detectChanges() {} });
    component.report = report;
    component.finding = cause;
    component.ngOnChanges({ finding: {} });
    assert.deepEqual(component.below.map(o => o.key), ['k1', 'k2', 'k3', 'k4', 'k5', 'k6'], 'the open ones');
    assert.equal(component.belowMore, 1);
    component.finding = others[1];
    component.ngOnChanges({ finding: {} });
    assert.deepEqual([component.below, component.belowMore], [[], 0]);
});

test('every page a finding names is a link of the detail : the code, and the utility class the mistake is in', () => {
    const open = (label) => ({ kind: ESecurityActionKind.OPEN_PAGE, label });
    const fix = { kind: ESecurityActionKind.APPLY_CODE_FIX, label: 'Fix it' };
    const component = new SecurityFindingDetailC({}, {}, { detectChanges() {} });
    component.finding = finding('code', 'A mistake', 'HIGH', { actions: [fix, open('Open the code'), open('Open the utility class')] });
    component.ngOnChanges({ finding: {} });
    assert.deepEqual(component.pageActions.map(a => a.label), ['Open the code', 'Open the utility class']);
    assert.deepEqual(component.fixActions().map(a => a.label), ['Fix it'], 'a link is no button');
    component.finding = finding('other', 'Another one');
    component.ngOnChanges({ finding: {} });
    assert.deepEqual(component.pageActions, []);
    const page = fs.readFileSync(path.join(REPORT, 'security-report-page/security-report-page.c.html'), 'utf8');
    assert.match(page, /\(openPage\)="openPage\(selected, \$event\)"/);
});

test('the code of a finding is installed by a fix, or shows how it is written by hand', () => {
    const component = new SecurityFindingDetailC({}, {}, { detectChanges() {} });
    const suggested = (kind) => {
        component.finding = finding('code', 'With code', 'HIGH', { suggestedCode: '// code', actions: [{ kind, label: 'Fix it' }, { kind: ESecurityActionKind.OPEN_PAGE, label: 'Open' }] });
        return component.isInstalledByAFix();
    };
    for (const kind of [ESecurityActionKind.ADD_ROW_SCOPE_HOOK, ESecurityActionKind.REPLACE_HOOK_CODE, ESecurityActionKind.APPLY_CODE_FIX]) assert.equal(suggested(kind), true, kind);
    // The custom API in the place of an aggregate API, the first lines of a public one : no fix writes them.
    for (const kind of [ESecurityActionKind.REVOKE_GRANT, ESecurityActionKind.NARROW_GROUP, ESecurityActionKind.REQUIRE_TOKEN_ACCESS]) assert.equal(suggested(kind), false, kind);
    const html = fs.readFileSync(path.join(REPORT, 'security-finding-detail/security-finding-detail.c.html'), 'utf8');
    assert.match(html, /read only\{\{ isInstalledByAFix\(\) \? ', the fix below installs it' : '' \}\}/);
});

test('the page of the groups says that an aggregate API belongs in a custom API', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = path.join(ROOT, 'src/app/modules/permissions/group/supported-api/supported-api.c.html');
    const html = fs.readFileSync(file, 'utf8');
    assert.deepEqual(parseTemplate(html, file, { preserveWhitespaces: false }).errors || [], []);
    const chip = html.slice(html.indexOf('g-chip--warn'), html.indexOf('From custom APIs only'));
    assert.match(chip, /isDependentOnGroup && \(dataItem\.id === EAPIId\.SCHEMA_POST_AGGREGATE \|\| dataItem\.id === EAPIId\.GEN_POST_AGGREGATE\)/);
    assert.match(chip, /g\.sys\.db\.aggregate/);
    assert.equal(ESecurityFindingType.GROUP_AGGREGATE_APIS, 'GROUP_AGGREGATE_APIS');
});

test('the detail links to the finding it goes with, and says the other databases', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = path.join(REPORT, 'security-finding-detail/security-finding-detail.c.html');
    const html = fs.readFileSync(file, 'utf8');
    assert.deepEqual(parseTemplate(html, file, { preserveWhitespaces: false }).errors || [], []);
    assert.match(html, /\*ngIf="finding\.cause as c"[\s\S]*\(click\)="show\.emit\(c\.key\)"/);
    assert.match(html, /\*ngFor="let b of below"[^>]*><a href="javascript:" \(click\)="show\.emit\(b\.key\)"/);
    assert.match(html, /finding\.target\?\.alsoIn\?\.length/);
    const page = fs.readFileSync(path.join(REPORT, 'security-report-page/security-report-page.c.html'), 'utf8');
    assert.match(page, /<app-security-finding-detail [\s\S]*?\(show\)="showByKey\(\$event\)"/);
});

test('the printed report fixes first what closes others, and leaves out of that list what is closed with it', () => {
    const { cause, report } = linked(3);
    report.findings.push(finding('alone', 'A grant too many', 'HIGH'));
    cause.target.alsoIn = ['shop_dev'];
    report.scope.seesAllRows = [{ table: 'shop.orders', who: 'persons whose role is <ROOT>', by: 'the settings of the table' }];
    const html = new SecurityPrintS().buildHtml(report, { generatedFor: 'me', includeSkipped: false, includeCode: false });
    const first = html.slice(html.indexOf('<ol class="prio">'), html.indexOf('</ol>'));
    assert.equal((first.match(/class="prio-n"/g) || []).length, 2, 'the cause and the one on its own');
    assert.ok(first.indexOf('Rows of orders are open') < first.indexOf('A grant too many'), 'equal severity : the one which closes more');
    assert.match(first, /closes 3 more/);
    assert.match(html, /Goes with : Rows of orders are open\. Fix that one first\./);
    assert.match(html, /Fixing this closes 3 more\./);
    assert.match(html, /also in <code>shop_dev<\/code>/);
    assert.match(html, /Who sees all rows <span class="count">1<\/span>[\s\S]*shop\.orders<\/b> persons whose role is &lt;ROOT&gt;/);
});

test('a report without a finding prints one page, unless someone sees all rows', () => {
    const { report } = linked(0);
    report.findings = [];
    const print = () => new SecurityPrintS().buildHtml(report, { generatedFor: 'me', includeSkipped: false, includeCode: false });
    assert.ok(!print().includes('<main>'));
    report.scope.seesAllRows = [{ table: 'shop.orders', who: 'the group support', by: 'the hook "Row scope"' }];
    assert.match(print(), /<main>[\s\S]*Who sees all rows/);
});

test('every kind of action has its icon, and every rule of the code is a finding', () => {
    for (const kind of Object.values(ESecurityActionKind)) {
        const icon = securityActionIcon(kind);
        assert.match(icon, /^fas fa-/);
        // The link to a page and "Open it again" are drawn by the detail itself.
        if (kind !== ESecurityActionKind.OPEN_PAGE && kind !== ESecurityActionKind.UNSKIP) assert.notEqual(icon, 'fas fa-wrench', kind);
    }
    const types = Object.values(ESecurityFindingType);
    assert.equal(new Set(types).size, types.length);
    for (const rule of SECURITY_CODE_RULES) assert.ok(types.includes(rule), rule);
    assert.equal(SECURITY_CODE_RULES.length, 21);
    for (const kind of SECURITY_CODE_ACTIONS) assert.ok(Object.values(ESecurityActionKind).includes(kind), kind);
});
