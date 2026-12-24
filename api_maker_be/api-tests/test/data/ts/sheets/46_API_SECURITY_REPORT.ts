import { ISheetFileFormat, ISheetFileTestRow } from '../../../interfaces/ISheetFileFormat';

/** The headers of a request of the application (its API user) for a person (its person token). */
const AS_PERSON = (person: 'secPerson1' | 'secPerson2') => `
    testGlobals.token = this.temp['secAppToken'];
    test.Headers['x-am-user-authorization'] = this.temp['${person}'];
`;
const ADMIN_PATH = `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`;

/** A scan of the account, with what it has to find. */
function scanOf(no: number, id: string, testName: string, validate: string): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/am-security-reports/$admin_path/scan',
        Body: { includeLiveCatalog: false },
        StatusCode: 200,
        Success: true,
        PreHook: ADMIN_PATH,
        Validate: validate,
    };
}

/** The row scoping hook of the report : how its main starts, and the first line of the guard of the internal calls the
 * report puts at the top of it. */
const HOOK = { language: 'typescript', label: 'TypeScript', main: 'async function main(g: T.IAMGlobal)', guard: 'if (!g.req.isApiRequestFromUser) return;' };

/**
 * The fixes of the report : on "orders" without a hook, the report adds its row scoping hook (without the stamping of
 * the owner and the guard of the internal calls, so the report has them to find), the hook runs in the sandbox for the
 * persons, the report rewrites it to stamp the owner, and puts the guard of the internal calls at the top of its main.
 */
function hookFixes(): ISheetFileTestRow[] {
    const no = 5301;
    const id = (n: number) => `L1-${n}`;
    const keys = `security_${HOOK.language}`;
    return [
        {
            TestName: 'The fixes of the report : the hook is written, run, rewritten and guarded',
        },
        {
            No: no,
            Id: id(1),
            TestName: `${HOOK.label} : no hook on orders`,
            Url: '/sites/collection-hooks/',
            Method: 'put',
            Body: { preHooks: [] },
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secHookDocId'];`,
        },
        {
            No: no + 1,
            Id: id(2),
            TestName: `${HOOK.label} : the scan finds orders unscoped, and the hook is written in TypeScript`,
            Url: '/sites/am-security-reports/$admin_path/scan',
            Body: { includeLiveCatalog: false },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                const missing = _.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
                expect(missing.status).eql('OPEN');
                const action = _.find(missing.actions, { kind: 'ADD_ROW_SCOPE_HOOK' });
                expect(action.params.languageLocked, 'no hook runs for orders : no language is imposed').eql(false);
                expect(action.choices.languages.map(o => o.value)).eql(['typescript']);
            `,
        },
        {
            No: no + 2,
            Id: id(3),
            TestName: `${HOOK.label} : the hook the report would add, seen first`,
            Url: '/sites/am-security-reports/$admin_path/preview',
            Body: {
                findingKey: 'ROW_SCOPE_MISSING|mongodb:inventory:orders',
                kind: 'ADD_ROW_SCOPE_HOOK',
                params: { codeLanguage: HOOK.language, stampOwnerOnWrites: false, guardInternalCalls: false },
            },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                expect(resp.data.refused, resp.data.refused).to.not.exist;
                expect(resp.data.codeLanguage).eql('${HOOK.language}');
                expect(resp.data.before).eql('');
                expect(resp.data.after).contain(${JSON.stringify(HOOK.main)});
                expect(resp.data.verdict).eql('SCOPES');
                expect(resp.data.covered).eql(['QUERY_FIND', 'BODY_FIND', 'UNSCOPABLE']);
                expect(resp.data.guardsInternalCalls).eql(false);
            `,
        },
        {
            No: no + 3,
            Id: id(4),
            TestName: `${HOOK.label} : action : add the row scoping hook in ${HOOK.label}`,
            Url: '/sites/am-security-reports/$admin_path/action',
            Body: {
                findingKey: 'ROW_SCOPE_MISSING|mongodb:inventory:orders',
                kind: 'ADD_ROW_SCOPE_HOOK',
                params: { codeLanguage: HOOK.language, stampOwnerOnWrites: false, guardInternalCalls: false },
            },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                expect(resp.data.record.success, resp.data.record.message).eql(true);
                const findings = resp.data.report.findings.filter(f => f.status === 'OPEN' && f.target.collectionName === 'orders' && f.target.instanceName === 'mongodb');
                expect(_.find(findings, { type: 'ROW_SCOPE_MISSING' }), 'orders is scoped').to.not.exist;
                const stamp = _.find(findings, { type: 'ROW_SCOPE_OWNER_NOT_STAMPED' });
                expect(stamp, 'the hook does not stamp the owner of the rows saved').to.exist;
                const rewrite = _.find(stamp.actions, { kind: 'REPLACE_HOOK_CODE' });
                expect(rewrite.params.codeLanguage).eql('${HOOK.language}');
                const guard = _.find(findings, { type: 'ROW_SCOPE_NO_INTERNAL_GUARD' });
                expect(_.find(guard.actions, { kind: 'ADD_INTERNAL_GUARD' }).params.codeLanguage).eql('${HOOK.language}');
                const review = _.find(stamp.hooksReviewed, { name: 'Row scope - orders' });
                expect(review.scopesQueryFind && review.scopesBodyFind && review.deniesUnscopable, 'the report reads the hook in ${HOOK.label}').eql(true);
                this.temp['${keys}_stamp'] = stamp.key;
                this.temp['${keys}_guard'] = guard.key;
            `,
        },
        {
            No: no + 4,
            Id: id(5),
            TestName: `${HOOK.label} : the hook is stored in ${HOOK.label}`,
            Url: '/sites/collection-hooks/query',
            Body: { find: { instanceName: 'mongodb', databaseName: 'inventory', collectionName: 'orders', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                expect(resp.data[0].preHooks.length).eql(1);
                const hook = resp.data[0].preHooks[0];
                expect(hook.name).eql('Row scope - orders');
                expect(hook.codeLanguage).eql('${HOOK.language}');
                expect(hook.hookCode).contain(${JSON.stringify(HOOK.main)});
            `,
        },
        {
            No: no + 5,
            Id: id(6),
            TestName: `${HOOK.label} : customer 1 only reads its own orders, through the hook in ${HOOK.label}`,
            Method: 'get',
            QueryParamsStr: 'limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `expect(resp.data.length).greaterThan(0);`,
            ValidateEachItem: `expect(item.customer_id).eql(1);`,
        },
        {
            No: no + 6,
            Id: id(7),
            TestName: `${HOOK.label} : a filter sent by customer 1 can not widen the rows to customer 2`,
            Method: 'get',
            QueryParamsStr: 'find={"customer_id":2}&limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `expect(resp.data.length).eql(0);`,
        },
        {
            No: no + 7,
            Id: id(8),
            TestName: `${HOOK.label} : aggregate is refused by the hook (fail closed)`,
            Params: '/aggregate',
            Body: [{ $match: {} }],
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 403,
            Success: false,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `expect(JSON.stringify(resp.errors)).contain('not available for row scoped users');`,
        },
        {
            No: no + 8,
            Id: id(9),
            TestName: `${HOOK.label} : the hook rewritten to stamp the owner, seen first : the code now and after, in ${HOOK.label}`,
            Url: '/sites/am-security-reports/$admin_path/preview',
            Body: { findingKey: '', kind: 'REPLACE_HOOK_CODE', params: { guardInternalCalls: false } },
            StatusCode: 200,
            Success: true,
            PreHook: `${ADMIN_PATH} body.findingKey = this.temp['${keys}_stamp'];`,
            Validate: `
                expect(resp.data.refused, resp.data.refused).to.not.exist;
                expect(resp.data.codeLanguage).eql('${HOOK.language}');
                expect(resp.data.before).contain(${JSON.stringify(HOOK.main)});
                expect(resp.data.after).contain(${JSON.stringify(HOOK.main)});
                expect(resp.data.after).not.eql(resp.data.before);
                expect(resp.data.covered).eql(['QUERY_FIND', 'BODY_FIND', 'STAMP_OWNER', 'UNSCOPABLE']);
            `,
        },
        {
            No: no + 9,
            Id: id(10),
            TestName: `${HOOK.label} : action : rewrite the hook, in ${HOOK.label}`,
            Url: '/sites/am-security-reports/$admin_path/action',
            Body: { findingKey: '', kind: 'REPLACE_HOOK_CODE', params: { guardInternalCalls: false } },
            StatusCode: 200,
            Success: true,
            PreHook: `${ADMIN_PATH} body.findingKey = this.temp['${keys}_stamp'];`,
            Validate: `
                expect(resp.data.record.success, resp.data.record.message).eql(true);
                expect(resp.data.record.message).contain('rewritten in');
                expect(_.find(resp.data.report.findings, { key: this.temp['${keys}_stamp'] }).status).eql('FIXED');
            `,
        },
        {
            No: no + 10,
            Id: id(11),
            TestName: `${HOOK.label} : a save by customer 1 which claims customer 2 is stamped with customer 1 by the hook in ${HOOK.label}`,
            Params: '/save-single-or-multiple',
            Body: { id: 990011, customer_id: 2, total: 1, product_id: 1, pincode: 111111, shipping_id: 1 },
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 201,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `
                expect(resp.data.customer_id).eql(1);
                this.temp['${keys}_order'] = resp.data._id;
            `,
        },
        {
            No: no + 11,
            Id: id(12),
            TestName: `${HOOK.label} : customer 2 can not read the order customer 1 saved`,
            Method: 'get',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: `${AS_PERSON('secPerson2')} finalUrl = finalUrl + '/get-by-id/' + this.temp['${keys}_order'];`,
            Validate: `expect(resp.data == null, 'no row of another person').eql(true);`,
        },
        {
            No: no + 12,
            Id: id(13),
            TestName: `${HOOK.label} : the guard of the internal calls, seen first`,
            Url: '/sites/am-security-reports/$admin_path/preview',
            Body: { findingKey: '', kind: 'ADD_INTERNAL_GUARD' },
            StatusCode: 200,
            Success: true,
            PreHook: `${ADMIN_PATH} body.findingKey = this.temp['${keys}_guard'];`,
            Validate: `
                expect(resp.data.refused, resp.data.refused).to.not.exist;
                expect(resp.data.after).contain(${JSON.stringify(HOOK.guard)});
                expect(resp.data.guardsInternalCalls).eql(true);
                expect(resp.data.verdict).eql('SCOPES');
            `,
        },
        {
            No: no + 13,
            Id: id(14),
            TestName: `${HOOK.label} : action : let the internal calls through`,
            Url: '/sites/am-security-reports/$admin_path/action',
            Body: { findingKey: '', kind: 'ADD_INTERNAL_GUARD' },
            StatusCode: 200,
            Success: true,
            PreHook: `${ADMIN_PATH} body.findingKey = this.temp['${keys}_guard'];`,
            Validate: `
                expect(resp.data.record.success, resp.data.record.message).eql(true);
                expect(_.find(resp.data.report.findings, { key: this.temp['${keys}_guard'] }).status).eql('FIXED');
                const open = resp.data.report.findings.filter(f => f.status === 'OPEN' && f.category === 'ROW_GATE' && f.target.instanceName === 'mongodb' && f.target.collectionName === 'orders');
                // The rows are the person's own now ; that a person decides the total of them is another question.
                expect(open.map(f => f.key), 'nothing of the row scope is left on orders').eql(['ROW_WRITE_TRUSTED_COLUMN|mongodb:inventory:orders']);
            `,
        },
        {
            No: no + 14,
            Id: id(15),
            TestName: `${HOOK.label} : the guard is the first lines of main`,
            Url: '/sites/collection-hooks/query',
            Body: { find: { instanceName: 'mongodb', databaseName: 'inventory', collectionName: 'orders', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                const code = resp.data[0].preHooks[0].hookCode;
                const main = code.indexOf(${JSON.stringify(HOOK.main)});
                const guard = code.indexOf(${JSON.stringify(HOOK.guard)});
                expect(main, code).greaterThan(-1);
                expect(guard, code).greaterThan(main);
                expect(code.slice(main + ${JSON.stringify(HOOK.main)}.length, guard).trim().replace(/[{\\s]/g, ''), 'nothing comes before the guard in main').eql('');
            `,
        },
        {
            No: no + 15,
            Id: id(16),
            TestName: `${HOOK.label} : customer 2 only reads its own orders through the guarded hook`,
            Method: 'get',
            QueryParamsStr: 'limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson2'),
            Validate: `expect(resp.data.length).greaterThan(0);`,
            ValidateEachItem: `expect(item.customer_id).eql(2);`,
        },
    ];
}

/** A custom API which answers without a token and turns the checks of TLS off, in two places : lines 4 and 5. */
function tlsOffApi() {
    const name = 'sec_code_typescript';
    return {
        apiDocs: '',
        functionBasicInfo: `import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: '${name}',\n    label: '${name}',\n    path: '/${name}',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = customApi;`,
        functionCode: `import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    const first = { rejectUnauthorized: false, timeout: 5 };\n    const second = { rejectUnauthorized: false, timeout: 9 };\n    return { verify: first.rejectUnauthorized, second: second.rejectUnauthorized };\n}\nmodule.exports = main;`,
        codeLanguage: 'typescript',
        user: '',
    };
}

/** An action of the page on a finding whose key a row before kept. */
function actionOn(no: number, id: string, testName: string, key: string, kind: string, validate: string, extra: any = {}): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/am-security-reports/$admin_path/action',
        Body: { findingKey: '', kind, ...extra },
        StatusCode: 200,
        Success: true,
        PreHook: `${ADMIN_PATH} body.findingKey = this.temp['${key}'];`,
        Validate: validate,
    };
}

/** A call of the custom API of the sheet, and what it answers. */
function callOf(no: number, id: string, testName: string, answer: any): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/custom-api/$admin_path/sec_code_typescript',
        Body: {},
        StatusCode: 200,
        Success: true,
        PreHook: ADMIN_PATH,
        Validate: `expect(resp.data).eql(${JSON.stringify(answer)});`,
    };
}

/**
 * The scan of the code : a public custom API turns the checks of TLS off in two places. The report finds each place in
 * the code, at its line ; fixes it in one click where the code is kept (the code which runs then answers so) ; refuses
 * a fix made for code which changed since the scan ; and makes the API need a token again.
 */
function codeScanRows(): ISheetFileTestRow[] {
    const fixed = (key: string) => `
        expect(resp.data.record.success, resp.data.record.message).eql(true);
        expect(_.find(resp.data.report.findings, { key: this.temp['${key}'] }).status).eql('FIXED');
    `;
    return [
        {
            TestName: 'The scan of the code : leaks of the code itself, found and fixed in one click',
        },
        {
            No: 5440,
            Id: 'C-typescript-1',
            TestName: 'Save a public custom API which turns the checks of TLS off',
            Url: '/sites/functions',
            Body: tlsOffApi(),
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            PostHook: `this.temp['sec_code_typescript'] = resp.data._id;`,
        },
        callOf(5441, 'C-typescript-2', 'Call it : the checks are off', { verify: false, second: false }),
        scanOf(5444, 'C-3', 'Scan : the checks of TLS off are found in the code, at their lines', `
            const open = (line) => resp.data.findings.find(f => f.type === 'CODE_TLS_VERIFY_DISABLED' && f.target.codeName === 'sec_code_typescript' && f.target.line === line && f.status === 'OPEN');
            for (const [line, key] of [[4, 'tls'], [5, 'tls2']]) {
                const found = open(line);
                expect(found, 'line ' + line).to.exist;
                expect(found.category).eql('CODE');
                expect(found.severity).eql('HIGH');
                expect(found.target.codeLanguage).eql('typescript');
                expect(found.target.codeKind).eql('CUSTOM_API');
                expect(found.target.snippet).contain('rejectUnauthorized: false');
                expect(_.find(found.actions, { kind: 'APPLY_CODE_FIX' }).isRecommended).eql(true);
                this.temp['sec_code_typescript_' + key] = found.key;
            }
            const pub = resp.data.findings.find(f => f.type === 'CUSTOM_API_PUBLIC' && f.target.customApiName === 'sec_code_typescript' && f.status === 'OPEN');
            expect(_.find(pub.actions, { kind: 'REQUIRE_TOKEN_ACCESS' })).to.exist;
            this.temp['sec_code_typescript_public'] = pub.key;
            expect(resp.data.scope.codeUnits).greaterThan(0);
            expect(resp.data.scope.codeLanguages).include('JavaScript / TypeScript');
        `),
        {
            No: 5478,
            Id: 'C-3A',
            TestName: 'Export as markdown : the findings of the code are in it, under their own heading',
            Url: '/sites/am-security-reports/$admin_path/export',
            Body: { format: 'md' },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                const content = resp.data.content;
                expect(content).contain('### Code : what the code itself leaks');
                expect(content).contain('- Type : CODE_TLS_VERIFY_DISABLED');
                expect(content).contain(this.temp['sec_code_typescript_tls']);
            `,
        },
        {
            No: 5445,
            Id: 'C-4',
            TestName: 'The fix of line 4, seen first : one word changes',
            Url: '/sites/am-security-reports/$admin_path/preview',
            Body: { findingKey: '', kind: 'APPLY_CODE_FIX' },
            StatusCode: 200,
            Success: true,
            PreHook: `${ADMIN_PATH} body.findingKey = this.temp['sec_code_typescript_tls'];`,
            Validate: `
                expect(resp.data.codeLanguage).eql('typescript');
                expect(resp.data.line).eql(4);
                expect(resp.data.after).eql(resp.data.before.replace('rejectUnauthorized: false, timeout: 5', 'rejectUnauthorized: true, timeout: 5'));
            `,
        },
        actionOn(5449, 'C-typescript-5', 'Action : turn the checks of TLS back on in line 4, without a scan after it', 'sec_code_typescript_tls', 'APPLY_CODE_FIX', `
            expect(resp.data.record.success, resp.data.record.message).eql(true);
        `, { rescan: false }),
        actionOn(5448, 'C-7', 'The fix of line 5 the scan proposed : refused, the code changed since the scan', 'sec_code_typescript_tls2', 'APPLY_CODE_FIX', `
            expect(resp.data.record.success).eql(false);
            expect(resp.data.record.message).contain('changed since the scan');
        `),
        scanOf(5457, 'C-7A', 'Scan again : line 4 is fixed, line 5 is still found, with a fix for the code as it is now', `
            expect(_.find(resp.data.findings, { key: this.temp['sec_code_typescript_tls'] }).status).eql('FIXED');
            const second = _.find(resp.data.findings, { key: this.temp['sec_code_typescript_tls2'] });
            expect(second.status, 'the same finding : its key does not name its place').eql('OPEN');
            expect(second.target.line).eql(5);
        `),
        actionOn(5458, 'C-7B', 'Action : turn the checks of TLS back on in line 5', 'sec_code_typescript_tls2', 'APPLY_CODE_FIX', fixed('sec_code_typescript_tls2')),
        callOf(5450, 'C-typescript-6', 'Call it : the fixed code runs', { verify: true, second: true }),
        actionOn(5451, 'C-8', 'Action : the API needs a token', 'sec_code_typescript_public', 'REQUIRE_TOKEN_ACCESS', fixed('sec_code_typescript_public')),
        {
            No: 5452,
            Id: 'C-9',
            TestName: 'The API is saved with its Basic Info changed and its code as fixed',
            Url: '/sites/functions/query',
            Body: { find: { name: 'sec_code_typescript', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                const api = resp.data[0];
                expect(api.apiAccessType).eql('TOKEN_ACCESS');
                expect(api.functionBasicInfo).contain('T.EAPIAccessType.TOKEN_ACCESS');
                expect(api.functionCode).contain('const first = { rejectUnauthorized: true, timeout: 5 };');
                expect(api.functionCode).contain('const second = { rejectUnauthorized: true, timeout: 9 };');
                expect(api.codeLanguage).eql('typescript');
                expect(_.find(api.versions, { isActive: true }).apiCodeStr).eql(api.functionCode);
            `,
        },
        {
            No: 5453,
            Id: 'C-typescript-10',
            TestName: 'Remove the custom API',
            Url: '/sites/functions/',
            Method: 'delete',
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['sec_code_typescript'];`,
        },
    ];
}

/** A hook which reads the person, then filters by a customer written in its code : every person gets the orders of
 * customer 1. It looks like a row scope, it is none. */
const FIXED_CUSTOMER_HOOK = `import * as T from 'types';

async function main(g: T.IAMGlobal) {
    const person = g.req.auth.authAMDB;
    if (!person) throw new Error('A person token is required.');
    g.req.query.find = { customer_id: 1 };
}
module.exports = main;`;

/** A hook which puts the person as one choice of an `$or` beside the filter of the caller : a caller who sends a
 * filter every row matches (`{"customer_id":{"$gt":0}}`) matches the other choice, and reads every row. */
const OR_HOOK = `import * as T from 'types';

async function main(g: T.IAMGlobal) {
    const me = g.req.auth.authAMDB.customer_id;
    const widen = (existing: any) => ({ $or: [existing || {}, { customer_id: me }] });
    g.req.query.find = widen(g.req.query.find);
    g.req.body = g.req.body || {};
    g.req.body.find = widen(g.req.body.find);
}
module.exports = main;`;

/** A hook which scopes get all and query only, picked by the id of the API : get-by-id, update-by-id, count ... run
 * with the filter their caller sends. */
const PICKING_HOOK = `import * as T from 'types';

async function main(g: T.IAMGlobal) {
    const me = g.req.auth.authAMDB.customer_id;
    const apiId = g.req.reqInfo.apiInfo.id;
    if (apiId === 'SCHEMA_GET_ALL') {
        g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: me }] };
    }
    if (apiId === 'SCHEMA_POST_QUERY') {
        g.req.body = g.req.body || {};
        g.req.body.find = { $and: [g.req.body.find || {}, { customer_id: me }] };
    }
}
module.exports = main;`;

/**
 * A hook which reads the person but filters by a fixed customer is no row scope : the report says orders are not
 * scoped, and customer 2 does read the orders of customer 1 through it. Nor is a hook which puts the person in an
 * `$or` beside the filter of the caller. A hook which picks the APIs it scopes by their id scopes those only.
 */
function fixedFilterRows(): ISheetFileTestRow[] {
    return [
        {
            TestName: 'A hook which reads the person but filters by a fixed customer : no row scope, and the report says so',
        },
        {
            No: 5479,
            Id: 'F-1',
            TestName: 'The hook of orders filters by customer 1 for everybody',
            Url: '/sites/collection-hooks/',
            Method: 'put',
            Body: { preHooks: [{ name: 'Orders of customer 1', isActive: true, codeLanguage: 'typescript', hookCode: FIXED_CUSTOMER_HOOK }] },
            StatusCode: 200,
            Success: true,
            PreHook: `
                finalUrl = finalUrl + this.temp['secHookDocId'];
                body.preHooks[0]._id = new (require('mongodb').ObjectId)().toString();
            `,
        },
        {
            No: 5480,
            Id: 'F-2',
            TestName: 'Customer 2 reads the orders of customer 1 : the filter is not the person',
            Method: 'get',
            QueryParamsStr: 'limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson2'),
            Validate: `expect(resp.data.length).greaterThan(0);`,
            ValidateEachItem: `expect(item.customer_id).eql(1);`,
        },
        scanOf(5481, 'F-3', 'Scan : orders are not scoped, the hook is read and found to filter by no person', `
            const missing = _.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
            expect(missing, 'orders are reported as not scoped').to.exist;
            expect(missing.status).eql('OPEN');
            const review = _.find(missing.hooksReviewed, { name: 'Orders of customer 1' });
            expect(review, 'the hook is reviewed').to.exist;
            expect(review.scopesQueryFind, 'its filter holds no person').eql(false);
            expect(_.find(missing.actions, { kind: 'ADD_ROW_SCOPE_HOOK' })).to.exist;
            expect(_.find(missing.evidence, { label: 'Writes the filter without the person' }).value).eql('Orders of customer 1');
        `),
        {
            No: 5510,
            Id: 'F-4',
            TestName: 'The hook of orders puts the person in an $or beside the filter of the caller',
            Url: '/sites/collection-hooks/',
            Method: 'put',
            Body: { preHooks: [{ name: 'Mine or what I ask', isActive: true, codeLanguage: 'typescript', hookCode: OR_HOOK }] },
            StatusCode: 200,
            Success: true,
            PreHook: `
                finalUrl = finalUrl + this.temp['secHookDocId'];
                body.preHooks[0]._id = new (require('mongodb').ObjectId)().toString();
            `,
        },
        {
            No: 5511,
            Id: 'F-5',
            TestName: 'Customer 2 sends a filter every row matches, and reads the orders of customer 1 too',
            Method: 'get',
            QueryParamsStr: 'find={"customer_id":{"$gt":0}}&limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson2'),
            Validate: `expect(resp.data.map(order => order.customer_id), 'the rows of others come back').include(1);`,
        },
        scanOf(5512, 'F-6', 'Scan : orders are not scoped, and the report says the hook lets others through', `
            const missing = _.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
            expect(missing.status).eql('OPEN');
            expect(missing.description).contain('one choice of an $or');
            expect(_.find(missing.evidence, { label: 'Filter which lets others through' }).value).eql('Mine or what I ask (OR)');
            const review = _.find(missing.hooksReviewed, { name: 'Mine or what I ask' });
            expect(review.mergeStyle).eql('OR');
            expect(review.verdict).eql('NOT_A_ROW_SCOPE');
        `),
        {
            No: 5513,
            Id: 'F-7',
            TestName: 'The hook of orders scopes get all and query only, picked by the id of the API',
            Url: '/sites/collection-hooks/',
            Method: 'put',
            Body: { preHooks: [{ name: 'Get all and query only', isActive: true, codeLanguage: 'typescript', hookCode: PICKING_HOOK }] },
            StatusCode: 200,
            Success: true,
            PreHook: `
                finalUrl = finalUrl + this.temp['secHookDocId'];
                body.preHooks[0]._id = new (require('mongodb').ObjectId)().toString();
            `,
        },
        {
            No: 5514,
            Id: 'F-8',
            TestName: 'Get all is scoped : customer 1 reads its own orders only',
            Method: 'get',
            QueryParamsStr: 'limit=100',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `expect(resp.data.length).greaterThan(0);`,
            ValidateEachItem: `expect(item.customer_id).eql(1);`,
        },
        {
            No: 5515,
            Id: 'F-9',
            TestName: 'Customer 1 gets the order of customer 2 by its id : get-by-id is no API the hook picks',
            Method: 'get',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: `${AS_PERSON('secPerson1')} finalUrl = finalUrl + '/get-by-id/' + this.temp['secOrder2Id'];`,
            Validate: `
                const order = Array.isArray(resp.data) ? resp.data[0] : resp.data;
                expect(order.customer_id, 'the order of customer 2 comes back').eql(2);
            `,
        },
        scanOf(5516, 'F-10', 'Scan : orders are scoped for the APIs the hook picks only, get-by-id is listed open', `
            const partial = _.find(resp.data.findings, { key: 'ROW_SCOPE_PARTIAL|mongodb:inventory:orders' });
            expect(partial, 'orders are partly scoped').to.exist;
            expect(partial.status).eql('OPEN');
            for (const open of ['SCHEMA_GET_BY_ID', 'SCHEMA_PUT_UPDATE_BY_ID', 'SCHEMA_POST_COUNT']) expect(partial.target.apiIds).include(open);
            expect(partial.target.apiIds).to.not.include('SCHEMA_GET_ALL');
            expect(partial.target.apiIds).to.not.include('SCHEMA_POST_QUERY');
            expect(partial.description).contain('only for the APIs it picks by their id');
            const review = _.find(partial.hooksReviewed, { name: 'Get all and query only' });
            expect(review.verdict).eql('PARTIAL');
            expect(review.pickedApis).include('SCHEMA_GET_ALL');
            expect(review.pickedApis).to.not.include('SCHEMA_GET_BY_ID');
            const missing = _.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
            expect(!missing || missing.status === 'FIXED', 'the hook scopes some APIs : no more a missing scope').eql(true);
        `),
    ];
}

/**
 * The settings of a table instead of a hook : the report writes whose the rows are into the settings of orders, and every
 * API of orders keeps each person to their own rows, the ones a hook has to refuse (aggregate, distinct) too.
 */
function rowSettingsRows(): ISheetFileTestRow[] {
    const asPerson = (row: ISheetFileTestRow, person: 'secPerson1' | 'secPerson2', url = ''): ISheetFileTestRow => ({
        Headers: { 'x-am-user-authorization': '' },
        ...row,
        PreHook: `${AS_PERSON(person)} ${url}`,
    });
    const answered = { StatusCode: 200, Success: true };
    return [
        {
            TestName: 'The settings of a table say whose its rows are : no hook, and every API keeps to it',
        },
        {
            No: 6632,
            Id: 'R-1',
            TestName: 'No hook on orders',
            Url: '/sites/collection-hooks/',
            Method: 'put',
            Body: { preHooks: [] },
            ...answered,
            PreHook: `finalUrl = finalUrl + this.temp['secHookDocId'];`,
        },
        scanOf(6633, 'R-2', 'Scan : orders are not scoped, and the settings are the first fix', `
            const missing = _.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
            expect(missing.status).eql('OPEN');
            const first = missing.actions[0];
            expect([first.kind, first.isRecommended]).eql(['SET_ROW_ACCESS', true]);
            expect(first.params).to.include({ rowAccess: 'owner', ownerColumn: 'customer_id', identity: 'authAMDB', identityField: 'customer_id' });
            expect(missing.actions.filter(o => o.isRecommended)).to.have.length(1);
        `),
        {
            No: 6634,
            Id: 'R-3',
            TestName: 'The change of the settings, seen first',
            Url: '/sites/am-security-reports/$admin_path/preview',
            Body: { findingKey: 'ROW_SCOPE_MISSING|mongodb:inventory:orders', kind: 'SET_ROW_ACCESS' },
            ...answered,
            PreHook: ADMIN_PATH,
            Validate: `
                expect(resp.data.refused, resp.data.refused).to.not.exist;
                expect(resp.data.before).to.not.contain('rowAccess');
                expect(resp.data.after).contain("rowAccess: 'owner'");
                expect(resp.data.after).contain("rowOwner: { column: 'customer_id', identity: 'authAMDB.customer_id' }");
            `,
        },
        actionOnFinding(6635, 'R-4', 'Action : limit persons to their own rows', 'ROW_SCOPE_MISSING|mongodb:inventory:orders', 'SET_ROW_ACCESS', `
            expect(resp.data.record.success, resp.data.record.message).eql(true);
            expect(_.find(resp.data.report.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' }).status).eql('FIXED');
            const open = resp.data.report.findings.filter(o => o.status === 'OPEN' && o.category === 'ROW_GATE' && o.target.instanceName === 'mongodb' && o.target.databaseName === 'inventory' && o.target.collectionName === 'orders');
            expect(open.map(o => o.type).filter(type => type.startsWith('ROW_SCOPE')), 'nothing of the row scope is left').eql([]);
        `),
        {
            No: 6636,
            Id: 'R-5',
            TestName: 'The settings keep what they said before : the person token of customers_token',
            Url: '/sites/instance-api-settings/query',
            Body: { find: { instanceName: 'mongodb', databaseName: 'inventory', collectionName: 'orders', apiId: '__COLLECTION_SETTINGS__', user: '' } },
            ...answered,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                expect(resp.data[0].authProviders).eql(['customers_token']);
                expect(resp.data[0].rowAccess).eql('owner');
                expect(resp.data[0].rowOwner).eql({ column: 'customer_id', identity: 'authAMDB.customer_id' });
            `,
        },
        actionOnFinding(6655, 'R-5A', 'Action : persons may write the total of their orders, the settings say so', 'ROW_WRITE_TRUSTED_COLUMN|mongodb:inventory:orders', 'MARK_WRITABLE_COLUMNS', `
            expect(resp.data.record.success, resp.data.record.message).eql(true);
            expect(_.find(resp.data.report.findings, { key: 'ROW_WRITE_TRUSTED_COLUMN|mongodb:inventory:orders' }).status).eql('FIXED');
        `),
        asPerson({
            No: 6637,
            Id: 'R-6',
            TestName: 'Customer 1 reads its own orders only, without a hook',
            Method: 'get',
            QueryParamsStr: 'limit=100',
            ...answered,
            Validate: `
                expect(resp.data.length).greaterThan(0);
                this.temp['secOwnCount'] = resp.data.length;
            `,
            ValidateEachItem: `expect(item.customer_id).eql(1);`,
        }, 'secPerson1'),
        asPerson({
            No: 6638,
            Id: 'R-7',
            TestName: 'A filter sent by customer 1 can not widen the rows',
            Method: 'get',
            QueryParamsStr: 'find={"$or":[{"customer_id":2},{"customer_id":{"$gt":0}}]}&limit=100',
            ...answered,
            Validate: `expect(resp.data.length).eql(this.temp['secOwnCount']);`,
            ValidateEachItem: `expect(item.customer_id).eql(1);`,
        }, 'secPerson1'),
        asPerson({
            No: 6639,
            Id: 'R-8',
            TestName: 'The order of customer 2 is not there for customer 1',
            Method: 'get',
            Validate: `expect(resp.data == null, 'no row for a foreign id').eql(true);`,
        }, 'secPerson1', `finalUrl = finalUrl + '/get-by-id/' + this.temp['secOrder2Id'];`),
        asPerson({
            No: 6640,
            Id: 'R-9',
            TestName: 'Aggregate works on the rows of the person : no other customer in it',
            Params: '/aggregate',
            Body: [{ $group: { _id: '$customer_id', count: { $sum: 1 } } }],
            ...answered,
            Validate: `expect(resp.data).eql([{ _id: 1, count: this.temp['secOwnCount'] }]);`,
        }, 'secPerson1'),
        asPerson({
            No: 6641,
            Id: 'R-10',
            TestName: 'A pipeline which reads another collection is refused',
            Params: '/aggregate',
            Body: [{ $lookup: { from: 'customers', localField: 'customer_id', foreignField: 'customer_id', as: 'who' } }],
            StatusCode: 403,
            Success: false,
        }, 'secPerson1'),
        asPerson({
            No: 6642,
            Id: 'R-11',
            TestName: 'A save by customer 1 which claims customer 2 is saved as the one of customer 1',
            Params: '/save-single-or-multiple',
            Body: { id: 990031, customer_id: 2, total: 1, product_id: 1, pincode: 111111, shipping_id: 1 },
            StatusCode: 201,
            Success: true,
            Validate: `
                expect(resp.data.customer_id).eql(1);
                this.temp['secSettingsOrderId'] = resp.data._id;
            `,
        }, 'secPerson1'),
        asPerson({
            No: 6643,
            Id: 'R-12',
            TestName: 'Customer 2 can not remove it by a query',
            Params: '/query/delete',
            Body: { find: { id: 990031 } },
            Validate: `expect(JSON.stringify(resp.data || null)).to.not.contain('990031');`,
        }, 'secPerson2'),
        asPerson({
            No: 6644,
            Id: 'R-13',
            TestName: 'Customer 1 still has it, and gives it to nobody else',
            Method: 'put',
            Body: { total: 3, customer_id: 2 },
            ...answered,
            Validate: `expect([resp.data.total, resp.data.customer_id]).eql([3, 1]);`,
        }, 'secPerson1', `finalUrl = finalUrl + '/update-by-id/' + this.temp['secSettingsOrderId'];`),
    ];
}

/** A public custom API which knows its callers by nothing. */
const HEALTH_API = {
    apiDocs: '',
    functionBasicInfo: `import * as T from 'types';
let customApi: T.ICustomApiSettingsTypes = {
    name: 'sec_report_health',
    path: '/sec_report_health',
    requestMethod: T.ERequestMethod.GET, // asked by the monitoring
    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
};
module.exports = customApi;`,
    functionCode: `import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    return { up: true };\n}\nmodule.exports = main;`,
    codeLanguage: 'typescript',
    user: '',
};

/**
 * Two more fixes the report makes : a group nobody has goes with everything it would open, and a public API says who calls
 * it, so the report asks no more.
 */
function unusedGroupAndPublicApiRows(): ISheetFileTestRow[] {
    return [
        {
            TestName: 'A group nobody has is deleted, a public API says who calls it',
        },
        {
            No: 6645,
            Id: 'U-1',
            TestName: 'A group which opens everything, and nobody has it',
            Url: '/sites/groups',
            Body: { name: 'sec_report_unused', user: '', active: true, apisRegex: { allInstances: true, allSystemApis: true }, queryParams: {} },
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            PostHook: `this.temp['secUnusedGroupId'] = resp.data._id;`,
        },
        {
            No: 6646,
            Id: 'U-2',
            TestName: 'A public custom API',
            Url: '/sites/functions',
            Body: HEALTH_API,
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            PostHook: `this.temp['secHealthApiId'] = resp.data._id;`,
        },
        scanOf(6647, 'U-3', 'Scan : one finding for the group, whatever it would open ; the API is asked who calls it', `
            const open = resp.data.findings.filter(o => o.status === 'OPEN');
            expect(open.filter(o => o.target.groupName === 'sec_report_unused').map(o => o.key)).eql(['GROUP_UNUSED|sec_report_unused']);
            const others = _.flatMap(open.filter(o => o.type !== 'GROUP_UNUSED'), o => o.evidence);
            expect(JSON.stringify(others), 'no other finding is there because of it').to.not.contain('sec_report_unused');
            const api = _.find(open, { key: 'CUSTOM_API_PUBLIC|sec_report_health' });
            expect(api.severity).eql('LOW');
            expect(api.actions.map(o => o.kind)).include('SET_PUBLIC_ACCESS');
            expect(resp.data.summary.nextGrade, 'the way to the next grade is told').to.exist;
        `),
        actionOnFinding(6648, 'U-4', 'Action : delete the group', 'GROUP_UNUSED|sec_report_unused', 'DELETE_GROUP', `
            expect(resp.data.record.success, resp.data.record.message).eql(true);
            expect(_.find(resp.data.report.findings, { key: 'GROUP_UNUSED|sec_report_unused' }).status).eql('FIXED');
        `),
        {
            No: 6649,
            Id: 'U-5',
            TestName: 'The group is gone',
            Url: '/sites/groups/query',
            Body: { find: { name: 'sec_report_unused', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 0,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
        },
        {
            No: 6650,
            Id: 'U-6',
            TestName: 'Who calls the API is asked first : nothing is written without a reason',
            Url: '/sites/am-security-reports/$admin_path/action',
            Body: { findingKey: 'CUSTOM_API_PUBLIC|sec_report_health', kind: 'SET_PUBLIC_ACCESS', params: { check: 'NONE' } },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                expect(resp.data.record.success).eql(false);
                expect(resp.data.record.message).eql('Please say who calls the API, and why it sends no token.');
            `,
        },
        {
            No: 6651,
            Id: 'U-7',
            TestName: 'Action : say who calls it',
            Url: '/sites/am-security-reports/$admin_path/action',
            Body: { findingKey: 'CUSTOM_API_PUBLIC|sec_report_health', kind: 'SET_PUBLIC_ACCESS', params: { check: 'NONE', reason: 'The monitoring asks whether the server is up' } },
            StatusCode: 200,
            Success: true,
            PreHook: ADMIN_PATH,
            Validate: `
                expect(resp.data.record.success, resp.data.record.message).eql(true);
                const api = _.find(resp.data.report.findings, { key: 'CUSTOM_API_PUBLIC|sec_report_health' });
                expect(api.actions.map(o => o.kind), 'it is asked no more').to.not.include('SET_PUBLIC_ACCESS');
                expect(_.find(api.evidence, { label: 'Its settings say' }).value).contain('The monitoring asks');
            `,
        },
        {
            No: 6652,
            Id: 'U-8',
            TestName: 'It is in the Basic Info of the API, which keeps its comments',
            Url: '/sites/functions/query',
            Body: { find: { name: 'sec_report_health', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                expect(resp.data[0].publicAccess).eql({ check: 'NONE', reason: 'The monitoring asks whether the server is up' });
                expect(resp.data[0].functionBasicInfo).contain("publicAccess: { check: 'NONE', reason: 'The monitoring asks whether the server is up' }");
                expect(resp.data[0].functionBasicInfo).contain('// asked by the monitoring');
            `,
        },
        {
            No: 6653,
            Id: 'U-9',
            TestName: 'Remove the API',
            Url: '/sites/functions/',
            Method: 'delete',
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secHealthApiId'];`,
        },
    ];
}

/** The settings of the system API "Encrypt data" in TypeScript, with the access asked. */
const encryptSettings = (access: 'IS_PUBLIC' | 'TOKEN_ACCESS') => `import * as T from 'types';
let systemApi: T.ISystemApiSettingsTypes = {
    enableCaching: false,
    acceptOnlyEncryptedData: false,
    apiAccessType: T.EAPIAccessType.${access},
};
module.exports = systemApi;`;

/** A call of the system API "Encrypt data" by anyone : no token of an API user, and not the access token of the
 * installation either, which the harness sends with every row and which lets a request in as the admin panel. */
function encryptWithoutToken(no: number, id: string, testName: string, statusCode: number, validate?: string): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/system-api/$admin_path/encrypt-data',
        Body: { data: 'Diya' },
        Headers: { authorization: '' },
        StatusCode: statusCode,
        Success: statusCode === 200,
        PreHook: `${ADMIN_PATH} testGlobals.token = '';`,
        Validate: validate || (statusCode === 200 ? `expect(resp.data.length).greaterThan(0);` : undefined),
    };
}

/** An action of the page on a finding named by its key. */
function actionOnFinding(no: number, id: string, testName: string, findingKey: string, kind: string, validate: string): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/am-security-reports/$admin_path/action',
        Body: { findingKey, kind },
        StatusCode: 200,
        Success: true,
        PreHook: ADMIN_PATH,
        Validate: validate,
    };
}

/** The groups the API user of the application is in. */
const groupsOfTheApplication = (no: number, id: string, testName: string, groupNames: string[]): ISheetFileTestRow => ({
    No: no,
    Id: id,
    TestName: testName,
    Url: '/sites/api-users/',
    Method: 'put',
    Body: { user: '', groupNames },
    StatusCode: 200,
    Success: true,
    PreHook: `finalUrl = finalUrl + this.temp['secApiUserId']; body.user = ST.g.adminUser._id.toString();`,
    Validate: `expect(resp.data.groupNames).eql(${JSON.stringify(groupNames)});`,
});

/** The group "sec_report_off" as it is stored. */
const groupQuery = (no: number, id: string, testName: string, validate: string): ISheetFileTestRow => ({
    No: no,
    Id: id,
    TestName: testName,
    Url: '/sites/groups/query',
    Body: { find: { name: 'sec_report_off', user: '' } },
    StatusCode: 200,
    Success: true,
    DataCount: 1,
    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
    Validate: validate,
});

/**
 * The actions on groups and on system APIs, applied end to end. A group switched off still grants (a request reads the
 * groups by their names alone) : the report finds it, revokes its sensitive system APIs, turns a broad flag off and
 * freezes another to the grants it reached, each time keeping the rest of the group. A system API made public is found,
 * needs a token again, and settings switched off never open it.
 */
function groupAndSystemApiRows(): ISheetFileTestRow[] {
    const done = (message: string) => `
        expect(resp.data.record.success, resp.data.record.message).eql(true);
        expect(resp.data.record.message).eql(${JSON.stringify(message)});
    `;
    return [
        {
            TestName: 'A group switched off still grants : found, its sensitive system APIs revoked, its broad flags narrowed',
        },
        {
            No: 5482,
            Id: 'G-1',
            TestName: 'A group switched off, with sensitive system APIs and two broad flags',
            Url: '/sites/groups',
            Body: {
                name: 'sec_report_off',
                user: '',
                active: false,
                apisRegex: {
                    allInstances: false,
                    allDatabases: false,
                    allCollections: false,
                    allInstanceApis: true,
                    allFields: true,
                    allCustomApis: false,
                    allSystemApis: false,
                    allWebSocketEvents: true,
                },
                queryParams: {
                    instanceNames: ['mongodb'],
                    databaseNames: ['mongodb:inventory'],
                    collectionNames: ['mongodb:inventory:orders'],
                    supportedApiNames: [],
                    fields: [],
                    customApiNames: [],
                    systemApiNames: ['EXECUTE_PLAIN_QUERY', 'HASH_DATA', 'GET_SECRET'],
                    webSocketEventNames: [],
                },
            },
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            PostHook: `this.temp['secOffGroupId'] = resp.data._id;`,
        },
        groupsOfTheApplication(6630, 'G-1A', 'The API user of the application gets the group : a group nobody has is one finding, whatever it opens', ['sec_report_orders', 'sec_report_off']),
        scanOf(5483, 'G-2', 'Scan : the group is reported though it is switched off, and says so', `
            const dangerous = _.find(resp.data.findings, { key: 'GROUP_DANGEROUS_SYSTEM_API|sec_report_off' });
            expect(dangerous.status).eql('OPEN');
            expect(dangerous.severity).eql('HIGH');
            expect(_.find(dangerous.evidence, { label: 'State' }).value).match(/^switched off/);
            expect(_.find(dangerous.actions, { kind: 'REVOKE_GRANT' }).params.grantValues).eql(['EXECUTE_PLAIN_QUERY', 'GET_SECRET']);
            const events = _.find(resp.data.findings, { key: 'GROUP_ALL_WEB_SOCKET_EVENTS|sec_report_off' });
            expect(_.find(events.actions, { kind: 'NARROW_GROUP' }).params.mode).eql('off');
            const apis = _.find(resp.data.findings, { key: 'GROUP_ALL_INSTANCE_APIS|sec_report_off' });
            const freeze = _.find(apis.actions, { kind: 'NARROW_GROUP' });
            expect(freeze.params.mode).eql('freeze');
            expect(freeze.isRecommended).eql(true);
        `),
        actionOnFinding(5484, 'G-3', 'Action : revoke the sensitive system APIs', 'GROUP_DANGEROUS_SYSTEM_API|sec_report_off', 'REVOKE_GRANT', `
            ${done('2 grant(s) revoked from group "sec_report_off" : EXECUTE_PLAIN_QUERY, GET_SECRET.')}
            expect(_.find(resp.data.report.findings, { key: 'GROUP_DANGEROUS_SYSTEM_API|sec_report_off' }).status).eql('FIXED');
        `),
        groupQuery(5485, 'G-4', 'The other system API, the flags and the state of the group stay', `
            const group = resp.data[0];
            expect(group.queryParams.systemApiNames).eql(['HASH_DATA']);
            expect(group.queryParams.collectionNames).eql(['mongodb:inventory:orders']);
            expect(group.apisRegex.allInstanceApis).eql(true);
            expect(group.apisRegex.allWebSocketEvents).eql(true);
            expect(group.apisRegex.allFields).eql(true);
            expect(group.active).eql(false);
        `),
        actionOnFinding(5486, 'G-5', 'Action : turn off the flag of every WebSocket event', 'GROUP_ALL_WEB_SOCKET_EVENTS|sec_report_off', 'NARROW_GROUP', `
            ${done('allWebSocketEvents is off on group "sec_report_off".')}
            expect(_.find(resp.data.report.findings, { key: 'GROUP_ALL_WEB_SOCKET_EVENTS|sec_report_off' }).status).eql('FIXED');
        `),
        actionOnFinding(5487, 'G-6', 'Action : freeze the flag of every API of the collection to the APIs it reaches today', 'GROUP_ALL_INSTANCE_APIS|sec_report_off', 'NARROW_GROUP', `
            expect(resp.data.record.success, resp.data.record.message).eql(true);
            const said = resp.data.record.message.match(/^allInstanceApis is off on group "sec_report_off" ; (\\d+) explicit grant\\(s\\) keep what it reached today\\.$/);
            expect(said, resp.data.record.message).to.exist;
            this.temp['secFrozen'] = Number(said[1]);
            expect(this.temp['secFrozen']).greaterThan(10);
            expect(_.find(resp.data.report.findings, { key: 'GROUP_ALL_INSTANCE_APIS|sec_report_off' }).status).eql('FIXED');
        `),
        groupQuery(5488, 'G-7', 'Frozen : every API of orders is granted by name, the flags are off, the rest stays', `
            const group = resp.data[0];
            expect(group.apisRegex.allInstanceApis).eql(false);
            expect(group.apisRegex.allWebSocketEvents).eql(false);
            expect(group.apisRegex.allFields).eql(true);
            expect(group.queryParams.supportedApiNames.length).eql(this.temp['secFrozen']);
            expect(group.queryParams.supportedApiNames).include('mongodb:inventory:orders:SCHEMA_GET_ALL');
            expect(group.queryParams.supportedApiNames).include('mongodb:inventory:orders:SCHEMA_POST_AGGREGATE');
            expect(group.queryParams.systemApiNames).eql(['HASH_DATA']);
        `),
        groupsOfTheApplication(6631, 'G-7A', 'The API user of the application has its own group again', ['sec_report_orders']),
        {
            No: 5489,
            Id: 'G-8',
            TestName: 'Remove the group',
            Url: '/sites/groups/',
            Method: 'delete',
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secOffGroupId'];`,
        },
        {
            TestName: 'A public system API : found, made to need a token, and settings switched off never open it',
        },
        {
            No: 5490,
            Id: 'S-1',
            TestName: 'Settings of the system API "Encrypt data" which make it public',
            Url: '/sites/system-api-settings',
            Body: { apiId: 'ENCRYPT_DATA', sysApiSettingCode: encryptSettings('IS_PUBLIC'), user: '' },
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            Validate: `
                expect(resp.data.apiAccessType).eql('IS_PUBLIC');
                this.temp['secSysSettingsId'] = resp.data._id;
            `,
        },
        encryptWithoutToken(5491, 'S-2', 'Anyone calls it without a token', 200),
        scanOf(5492, 'S-3', 'Scan : the public system API is found, with the fix on its settings', `
            const found = _.find(resp.data.findings, { key: 'SYSTEM_API_PUBLIC|ENCRYPT_DATA' });
            expect(found.status).eql('OPEN');
            expect(found.category).eql('PUBLIC_ACCESS');
            expect(found.severity).eql('LOW');
            expect(found.title).eql('System API "Encrypt data" is public');
            expect(found.target.systemApiId).eql('ENCRYPT_DATA');
            expect(found.target.pageRoute).eql('/api-info/system-api/layout');
            expect(found.target.pageQuery.system_api).eql('ENCRYPT_DATA');
            expect(found.attackExample).contain('/encrypt-data');
            const action = _.find(found.actions, { kind: 'REQUIRE_TOKEN_ACCESS' });
            expect(action.isRecommended).eql(true);
            expect(action.params.systemApiSettingsId).eql(this.temp['secSysSettingsId']);
        `),
        actionOnFinding(5493, 'S-4', 'Action : the system API needs a token', 'SYSTEM_API_PUBLIC|ENCRYPT_DATA', 'REQUIRE_TOKEN_ACCESS', `
            ${done('Settings of the system API "Encrypt data" need a token now : apiAccessType is TOKEN_ACCESS.')}
            expect(_.find(resp.data.report.findings, { key: 'SYSTEM_API_PUBLIC|ENCRYPT_DATA' }).status).eql('FIXED');
        `),
        {
            No: 5494,
            Id: 'S-5',
            TestName: 'Only the word of the code changed : the settings are those of the same API, in use',
            Url: '/sites/system-api-settings/query',
            Body: { find: { apiId: 'ENCRYPT_DATA', user: '' } },
            StatusCode: 200,
            Success: true,
            DataCount: 1,
            PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
            Validate: `
                const settings = resp.data[0];
                expect(settings.apiAccessType).eql('TOKEN_ACCESS');
                expect(settings.sysApiSettingCode).eql(${JSON.stringify(encryptSettings('TOKEN_ACCESS'))});
                expect(settings.active).eql(true);
            `,
        },
        encryptWithoutToken(5495, 'S-6', 'Without a token it answers 401 now', 401),
        {
            No: 5496,
            Id: 'S-7',
            TestName: 'The settings say public again, but are switched off',
            Url: '/sites/system-api-settings/',
            Method: 'put',
            Body: { sysApiSettingCode: encryptSettings('IS_PUBLIC'), active: false },
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secSysSettingsId'];`,
        },
        encryptWithoutToken(5497, 'S-8', 'Settings which are switched off do not open it : 401 without a token', 401, `
            expect(resp.errors[0].message).eql('You are not authorized to access this API.');
        `),
        scanOf(5498, 'S-9', 'Scan : settings which are switched off are not in use, nothing is public', `
            expect(resp.data.findings.filter(f => f.key === 'SYSTEM_API_PUBLIC|ENCRYPT_DATA' && f.status === 'OPEN')).to.have.length(0);
        `),
        {
            No: 5499,
            Id: 'S-10',
            TestName: 'Remove the settings of the system API',
            Url: '/sites/system-api-settings/',
            Method: 'delete',
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secSysSettingsId'];`,
        },
    ];
}

/** The group of the application of the sheet as row 1 makes it, with `more` API of orders granted. */
const appGroup = (more: string[]) => ({
    name: 'sec_report_orders',
    user: '',
    active: true,
    apisRegex: {
        allInstances: false,
        allDatabases: false,
        allCollections: false,
        allInstanceApis: false,
        allFields: true,
        allCustomApis: false,
        allSystemApis: false,
        allWebSocketEvents: false,
    },
    queryParams: {
        instanceNames: ['mongodb'],
        databaseNames: ['mongodb:inventory'],
        collectionNames: ['mongodb:inventory:orders'],
        supportedApiNames: [
            'mongodb:inventory:orders:SCHEMA_GET_ALL',
            'mongodb:inventory:orders:SCHEMA_GET_BY_ID',
            'mongodb:inventory:orders:SCHEMA_POST_QUERY',
            'mongodb:inventory:orders:SCHEMA_POST_BULK_INSERT',
            'mongodb:inventory:orders:SCHEMA_PUT_UPDATE_BY_ID',
            'mongodb:inventory:orders:SCHEMA_POST_COUNT',
            'mongodb:inventory:orders:SCHEMA_POST_AGGREGATE',
            ...more.map(api => `mongodb:inventory:orders:${api}`),
        ],
        fields: [],
        customApiNames: [],
        systemApiNames: [],
        webSocketEventNames: [],
    },
});

/** The group of the application saved with `more` API of orders granted. */
function groupWith(no: number, id: string, testName: string, more: string[]): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/groups/',
        Method: 'put',
        Body: appGroup(more),
        StatusCode: 200,
        Success: true,
        PreHook: `
            body.user = ST.g.adminUser._id.toString();
            finalUrl = finalUrl + this.temp['secGroupId'];
        `,
    };
}

/**
 * The rows API Maker reads and writes itself for a request go through the row scoping of their table too : the rows a
 * `deep` brings, and the rows a master save changes. Customer 1 and customer 2 both have an order of product 1.
 */
function internalCallRows(): ISheetFileTestRow[] {
    return [
        {
            TestName: 'What API Maker reads and writes for a request is scoped too : deep and master save',
        },
        {
            No: 5500,
            Id: '19A',
            TestName: 'A deep from an order of customer 1 into orders brings orders of customer 1 only',
            Method: 'get',
            QueryParams: {
                limit: 100,
                deep: [{ s_key: 'product_id', t_col: 'orders', t_key: 'product_id', isMultiple: true }],
            },
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `
                expect(resp.data.length).greaterThan(0);
                for (const order of resp.data) {
                    expect(order.customer_id).eql(1);
                    const brought = Array.isArray(order.product_id) ? order.product_id : [order.product_id];
                    expect(brought.length, 'the deep brings the orders of product 1 of customer 1').greaterThan(0);
                    for (const other of brought) expect(other.customer_id, JSON.stringify(other)).eql(1);
                }
            `,
        },
        groupWith(5501, '19B', 'The application may master-save orders too', ['SCHEMA_MASTER_SAVE']),
        {
            No: 5502,
            Id: '19C',
            TestName: 'A master save by customer 1 which names the order of customer 2 does not change it',
            Params: '/master-save',
            Body: { _id: '', total: 7 },
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 400,
            Success: false,
            PreHook: `${AS_PERSON('secPerson1')} body._id = this.temp['secOrder2Id'];`,
            Validate: `expect(JSON.stringify(resp.errors)).to.not.contain('"total":7');`,
        },
        {
            No: 5503,
            Id: '19D',
            TestName: 'The order of customer 2 is still the one of customer 2, as it was',
            Method: 'get',
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 200,
            Success: true,
            PreHook: `${AS_PERSON('secPerson2')} finalUrl = finalUrl + '/get-by-id/' + this.temp['secOrder2Id'];`,
            Validate: `
                expect(resp.data, 'customer 2 still reads its order').to.exist;
                expect(resp.data.customer_id).eql(2);
                expect(resp.data.total).eql(42187);
            `,
        },
        {
            No: 5504,
            Id: '19E',
            TestName: 'A master save by customer 1 of an order of its own still works, stamped with customer 1',
            Params: '/master-save',
            Body: { id: 990002, customer_id: 2, total: 3, product_id: 1, pincode: 111111, shipping_id: 1 },
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 201,
            Success: true,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `
                const saved = Array.isArray(resp.data) ? resp.data[0] : resp.data;
                expect(saved.customer_id).eql(1);
                this.temp['secMasterOrderId'] = saved._id;
            `,
        },
        {
            No: 5509,
            Id: '19E1',
            TestName: 'A master save by customer 1 of that order, by its key, changes it : the rows of the person are found',
            Params: '/master-save',
            Body: { _id: '', total: 4 },
            Headers: { 'x-am-user-authorization': '' },
            StatusCode: 201,
            Success: true,
            PreHook: `${AS_PERSON('secPerson1')} body._id = this.temp['secMasterOrderId'];`,
            Validate: `
                const saved = Array.isArray(resp.data) ? resp.data[0] : resp.data;
                expect(saved.total).eql(4);
                expect(saved.customer_id).eql(1);
            `,
        },
        groupWith(5505, '19F', 'The application may not master-save orders any more', []),
        {
            No: 5506,
            Id: '19G',
            TestName: 'Customers is closed to the outside (NO_ACCESS), and the group of the application does not grant it',
            Url: '/sites/instance-api-settings',
            Body: {
                name: 'customers',
                instanceName: 'mongodb',
                databaseName: 'inventory',
                collectionName: 'customers',
                apiId: '__COLLECTION_SETTINGS__',
                instanceApiSettingCode: `import * as T from 'types';
let instanceColSetting: T.IInstanceApiSettingsTypes = {
    name: 'customers',
    apiAccessType: T.EAPIAccessType.NO_ACCESS,
};
module.exports = instanceColSetting;`,
                user: '',
                active: true,
            },
            StatusCode: 200,
            Success: true,
            PreHook: `body.user = ST.g.adminUser._id.toString();`,
            Validate: `
                expect(resp.data.apiAccessType).eql('NO_ACCESS');
                this.temp['secClosedCustomersId'] = resp.data._id;
            `,
        },
        {
            No: 5507,
            Id: '19H',
            TestName: 'A deep from orders into the closed customers is refused : no row of it comes back',
            Method: 'get',
            QueryParams: {
                limit: 5,
                deep: [{ s_key: 'customer_id', t_col: 'customers', t_key: 'customer_id' }],
            },
            Headers: { 'x-am-user-authorization': '', authorization: '' },
            StatusCode: 401,
            Success: false,
            PreHook: AS_PERSON('secPerson1'),
            Validate: `expect(JSON.stringify(resp.errors)).contain('not authorized');`,
        },
        {
            No: 5508,
            Id: '19I',
            TestName: 'Remove the settings which close customers',
            Url: '/sites/instance-api-settings/',
            Method: 'delete',
            StatusCode: 200,
            Success: true,
            PreHook: `finalUrl = finalUrl + this.temp['secClosedCustomersId'];`,
        },
    ];
}

/**
 * API Security Report & Actions.
 *
 * The story of one e-commerce collection : "orders" is granted to an application group, every customer can read every
 * order, the report says so, its actions require the person token and install the row scoping hook, and the same
 * calls then only return the rows of the person. The skip, the export and a second account are covered on the way ;
 * raw SQL in find is a plain value for every account. Then the hooks of every language, the scan of the code, a hook
 * which only looks like a row scope, the actions on groups and on a public system API. The git files
 * are covered by SecurityGitUtils.test.ts (jest), because the users of these sheets have no git remote. Everything
 * the sheet creates is removed at its end.
 */
const data: ISheetFileFormat = {
    name: 'API SECURITY REPORT',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'orders',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'A find carries no SQL of its own',
                },
                {
                    No: 4519,
                    Id: '0A',
                    TestName: 'Raw SQL in find is a plain value which matches no row : no account can turn SQL written in queries on',
                    Url: '/gen/$admin_path/mysql_8/inventory/orders',
                    Method: 'get',
                    QueryParams: {
                        find: '{"pincode":"__:1=1 OR 1=1"}',
                        limit: 100,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length, 'the value is compared as a string, nothing matches').eql(0);`,
                    // @formatter:on
                },
                {
                    No: 3429,
                    Id: '1',
                    TestName: 'Create the group with explicit grants on orders',
                    Url: '/sites/groups',
                    Body: {
                        name: 'sec_report_orders',
                        user: '',
                        active: true,
                        apisRegex: {
                            allInstances: false,
                            allDatabases: false,
                            allCollections: false,
                            allInstanceApis: false,
                            allFields: true,
                            allCustomApis: false,
                            allSystemApis: false,
                            allWebSocketEvents: false,
                        },
                        queryParams: {
                            instanceNames: ['mongodb'],
                            databaseNames: ['mongodb:inventory'],
                            collectionNames: ['mongodb:inventory:orders'],
                            supportedApiNames: [
                                'mongodb:inventory:orders:SCHEMA_GET_ALL',
                                'mongodb:inventory:orders:SCHEMA_GET_BY_ID',
                                'mongodb:inventory:orders:SCHEMA_POST_QUERY',
                                'mongodb:inventory:orders:SCHEMA_POST_BULK_INSERT',
                                'mongodb:inventory:orders:SCHEMA_PUT_UPDATE_BY_ID',
                                'mongodb:inventory:orders:SCHEMA_POST_COUNT',
                                'mongodb:inventory:orders:SCHEMA_POST_AGGREGATE',
                            ],
                            fields: [],
                            customApiNames: [],
                            systemApiNames: [],
                            webSocketEventNames: [],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secGroupId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'An application group which reaches "orders" only, and an API user in it',
                },
                {
                    No: 3430,
                    Id: '2',
                    TestName: 'Create the API user of the application',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'sec_report_user',
                        username: 'sec_report_user',
                        groupNames: ['sec_report_orders'],
                        enablePasswordPath: true,
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secApiUserId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3431,
                    Id: '3',
                    TestName: 'Token of the API user (x-am-authorization)',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'sec_report_user',
                        p: '12345',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secAppToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    TestName: 'The first scan : orders belong to customers but need no person token',
                },
                {
                    No: 3432,
                    Id: '4',
                    TestName: 'Scan the account',
                    Url: '/sites/am-security-reports/$admin_path/scan',
                    Body: { includeLiveCatalog: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql('API Security Report');
                        expect(typeof resp.data.summary.score).eql('number');
                        expect(resp.data.summary.grade).to.be.oneOf(['A', 'B', 'C', 'D', 'F']);
                        expect(resp.data.history.length).greaterThan(0);
                        const noToken = _.find(resp.data.findings, { key: 'ROW_SCOPE_NO_PERSON_TOKEN|mongodb:inventory:orders' });
                        expect(noToken, 'orders should be reported as person owned without a person token').to.exist;
                        expect(noToken.status).eql('OPEN');
                        expect(noToken.severity).eql('HIGH');
                        expect(_.find(noToken.actions, { kind: 'REQUIRE_PERSON_TOKEN' }).choices.providers.map(o => o.name)).include('customers_token');
                        expect(_.find(resp.data.findings, { key: 'NO_PERSON_TOKEN_ANYWHERE' })).to.exist;
                        expect(_.find(resp.data.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' })).to.not.exist;
                        expect(_.find(resp.data.findings, { key: 'GROUP_ALL_INSTANCES|FullPermissionGroup' })).to.exist;
                        // SQL written in queries is gone : no account can turn it on, so nothing is found of it (a report made
                        // before lists its finding once more as FIXED).
                        expect(resp.data.findings.filter(f => f.type === 'PLATFORM_INLINE_SQL_ALLOWED' && f.status !== 'FIXED')).to.have.length(0);
                        for (const f of resp.data.findings) {
                            expect(f.key, 'every finding has a key').to.be.a('string');
                            // A finding of the scan before which is gone is listed once more as FIXED, with nothing left to do about it :
                            // an automatic scan (a local client of the account is connected) may have come first, with the live catalog.
                            if (f.status === 'FIXED') continue;
                            expect(f.actions.length, 'every finding offers an action : ' + f.key).greaterThan(0);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3433,
                    Id: '5',
                    TestName: 'Action : require the person token of customers_token on orders',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'ROW_SCOPE_NO_PERSON_TOKEN|mongodb:inventory:orders',
                        kind: 'REQUIRE_PERSON_TOKEN',
                        params: { providerNames: ['customers_token'] },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.record.success, resp.data.record.message).eql(true);
                        expect(resp.data.record.kind).eql('REQUIRE_PERSON_TOKEN');
                        expect(resp.data.report.actionLog[0].kind).eql('REQUIRE_PERSON_TOKEN');
                        const fixed = _.find(resp.data.report.findings, { key: 'ROW_SCOPE_NO_PERSON_TOKEN|mongodb:inventory:orders' });
                        expect(fixed.status).eql('FIXED');
                        expect(fixed.statusNote).contain('Fixed by');
                        const missing = _.find(resp.data.report.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
                        expect(missing, 'once the person token is required, the missing row scope is the finding').to.exist;
                        expect(missing.status).eql('OPEN');
                        expect(missing.severity).eql('CRITICAL');
                        expect(missing.target.collectionName).eql('orders');
                        expect(missing.target.apiIds).include('SCHEMA_GET_ALL');
                        const action = _.find(missing.actions, { kind: 'ADD_ROW_SCOPE_HOOK' });
                        expect(action.params.ownerColumn).eql('customer_id');
                        expect(action.params.identity).eql('authAMDB');
                        expect(action.isRecommended, 'the hook is not recommended while the token lacks the owner column').eql(false);
                        expect(action.choices.ownerColumns[0].name).eql('customer_id');
                        expect(action.choices.identities.map(o => o.identityField)).to.not.include('customer_id');
                        expect(action.choices.identities.map(o => o.identityField)).to.not.include('last_name');
                        const tokenField = _.find(missing.actions, { kind: 'ADD_TOKEN_FIELD' });
                        expect(tokenField, 'the report offers to put customer_id into the token').to.exist;
                        expect(tokenField.isRecommended).eql(true);
                        expect(tokenField.params.providerName).eql('customers_token');
                        expect(tokenField.params.tokenField).eql('customer_id');
                        expect(_.find(missing.evidence, { label: 'Token of customers_token carries' }).value).contain('first_name');
                        const groupChoices = action.choices.groups;
                        expect(groupChoices, 'the hook can be limited to groups, so the page lists them').to.be.an('array');
                        const mine = _.find(groupChoices, { name: 'sec_report_orders' });
                        expect(mine, 'the group which reaches orders is offered').to.exist;
                        expect(mine.reachesCollection).eql(true);
                        expect(mine.apiUserNames).include('sec_report_user');
                        expect(groupChoices[0].reachesCollection, 'the groups which reach the collection come first').eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 3434,
                    Id: '5A',
                    TestName: 'Action : carry customer_id in the token of customers_token',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'ROW_SCOPE_MISSING|mongodb:inventory:orders',
                        kind: 'ADD_TOKEN_FIELD',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.record.success, resp.data.record.message).eql(true);
                        const missing = _.find(resp.data.report.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
                        expect(missing.status).eql('OPEN');
                        const action = _.find(missing.actions, { kind: 'ADD_ROW_SCOPE_HOOK' });
                        // The settings of the table do the same without code : they are the first fix.
                        expect(_.filter(missing.actions, { isRecommended: true }).map(o => o.kind)).eql(['SET_ROW_ACCESS']);
                        expect(action.params.identityField).eql('customer_id');
                        expect(action.choices.identities.map(o => o.identityField)).include('customer_id');
                        expect(_.find(missing.actions, { kind: 'ADD_TOKEN_FIELD' })).to.not.exist;
                        expect(missing.suggestedCode).contain("const OWNER_COLUMN = 'customer_id';");
                        expect(missing.suggestedCode).contain("const IDENTITY_FIELD = 'customer_id';");
                    `,
                    // @formatter:on
                },
                {
                    No: 3435,
                    Id: '5B',
                    TestName: 'The provider now selects customer_id',
                    Url: '/sites/token-generators/query',
                    Body: {
                        find: {
                            name: 'customers_token',
                            user: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].select.customer_id).eql(1);
                        expect(resp.data[0].dbTokenGeneratorCode).contain('select: { customer_id: 1 }');
                    `,
                    // @formatter:on
                },
                {
                    No: 3436,
                    Id: '6',
                    TestName: 'Person token of customer 1 (PENELOPE)',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_token',
                        u: 'PENELOPE',
                        p: 'GUINESS',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secPerson1'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 3437,
                    Id: '7',
                    TestName: 'Person token of customer 2 (NICK)',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_token',
                        u: 'NICK',
                        p: 'WAHLBERG',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secPerson2'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 3438,
                    Id: '8',
                    TestName: 'Before the fix : customer 1 reads the orders of everybody',
                    Method: 'get',
                    QueryParamsStr: 'limit=100',
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).greaterThan(1);
                        expect(_.uniq(_.map(resp.data, 'customer_id')).length, 'orders of several customers come back').greaterThan(1);
                        this.temp['secOrder2Id'] = _.find(resp.data, { customer_id: 2 })._id;
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'The fix : a row scoping pre-hook on orders, with the defaults the report suggests',
                },
                {
                    No: 3439,
                    Id: '9',
                    TestName: 'Action : add the row scoping pre-hook',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'ROW_SCOPE_MISSING|mongodb:inventory:orders',
                        kind: 'ADD_ROW_SCOPE_HOOK',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.record.success, resp.data.record.message).eql(true);
                        expect(resp.data.record.message).contain('Row scope - orders');
                        const fixed = _.find(resp.data.report.findings, { key: 'ROW_SCOPE_MISSING|mongodb:inventory:orders' });
                        expect(fixed.status).eql('FIXED');
                        const openRowGate = resp.data.report.findings.filter(f => f.category === 'ROW_GATE' && f.status === 'OPEN' && f.target.instanceName === 'mongodb' && f.target.collectionName === 'orders');
                        // The rows are the person's own now ; that a person decides the total of them is another question.
                        expect(openRowGate.map(f => f.key), 'nothing of the row scope is left on orders').eql(['ROW_WRITE_TRUSTED_COLUMN|mongodb:inventory:orders']);
                        expect(resp.data.report.summary.fixed).greaterThan(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 3440,
                    Id: '10',
                    TestName: 'The hook is stored on the collection, active, and reads as scoping every family',
                    Url: '/sites/collection-hooks/query',
                    Body: {
                        find: {
                            instanceName: 'mongodb',
                            databaseName: 'inventory',
                            collectionName: 'orders',
                            user: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const hook = _.find(resp.data[0].preHooks, { name: 'Row scope - orders' });
                        expect(hook).to.exist;
                        expect(hook.isActive).eql(true);
                        expect(hook.hookCode).contain('$and');
                        expect(hook.hookCodeJS, 'the code was compiled').to.be.a('string');
                        this.temp['secHookDocId'] = resp.data[0]._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3441,
                    Id: '11',
                    TestName: 'After the fix : customer 1 only reads its own orders',
                    Method: 'get',
                    QueryParamsStr: 'limit=100',
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).greaterThan(0);
                        this.temp['secPerson1Count'] = resp.data.length;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.customer_id).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 3442,
                    Id: '12',
                    TestName: 'Customer 2 only reads its own orders',
                    Method: 'get',
                    QueryParamsStr: 'limit=100',
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson2'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).greaterThan(0);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.customer_id).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 3443,
                    Id: '13',
                    TestName: 'A filter sent by customer 1 can not widen the rows to customer 2',
                    Method: 'get',
                    QueryParamsStr: 'find={"customer_id":2}&limit=100',
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 3444,
                    Id: '14',
                    TestName: 'get-by-id of an order of customer 2 gives customer 1 nothing',
                    Method: 'get',
                    Headers: { 'x-am-user-authorization': '' },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                        finalUrl = finalUrl + '/get-by-id/' + this.temp['secOrder2Id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data == null, 'no row for a foreign id').eql(true);`,
                    // @formatter:on
                },
                {
                    No: 3445,
                    Id: '15',
                    TestName: 'The query API is scoped too',
                    Params: '/query',
                    Body: {
                        find: {},
                        limit: 100,
                    },
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(this.temp['secPerson1Count']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.customer_id).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 3446,
                    Id: '16',
                    TestName: 'The count API counts the rows of the person only',
                    Params: '/count',
                    Body: { find: {} },
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Number(resp.data)).eql(this.temp['secPerson1Count']);`,
                    // @formatter:on
                },
                {
                    No: 3447,
                    Id: '17',
                    TestName: 'Aggregate is refused for a row scoped person (fail closed)',
                    Params: '/aggregate',
                    Body: [{ $match: {} }],
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.errors)).contain('not available for row scoped users');`,
                    // @formatter:on
                },
                {
                    No: 3448,
                    Id: '18',
                    TestName: 'A save by customer 1 which claims customer 2 is stamped with customer 1',
                    Params: '/save-single-or-multiple',
                    Body: {
                        id: 990001,
                        customer_id: 2,
                        total: 1,
                        product_id: 1,
                        pincode: 111111,
                        shipping_id: 1,
                    },
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.customer_id).eql(1);
                        this.temp['secNewOrderId'] = resp.data._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3449,
                    Id: '19',
                    TestName: 'update-by-id of the order of customer 2 by customer 1 changes nothing',
                    Method: 'put',
                    Body: { total: 5 },
                    Headers: { 'x-am-user-authorization': '' },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                        finalUrl = finalUrl + '/update-by-id/' + this.temp['secOrder2Id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data == null || resp.data.total !== 5, 'the foreign row is untouched').eql(true);`,
                    // @formatter:on
                },
                ...internalCallRows(),
                {
                    No: 3450,
                    Id: '20',
                    TestName: 'Without a person token the orders APIs answer 401',
                    Method: 'get',
                    QueryParamsStr: 'limit=1',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['secAppToken'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Skipping a finding with a reason, and taking it back',
                },
                {
                    No: 3452,
                    Id: '22',
                    TestName: 'A skip without a reason is refused',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'GROUP_ALL_INSTANCES|FullPermissionGroup',
                        kind: 'SKIP',
                        params: { reason: '   ' },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.record.success).eql(false);
                        expect(resp.data.record.message).contain('reason');
                        expect(_.find(resp.data.report.findings, { key: 'GROUP_ALL_INSTANCES|FullPermissionGroup' }).status).eql('OPEN');
                    `,
                    // @formatter:on
                },
                {
                    No: 3451,
                    Id: '21',
                    TestName: 'Action : skip the finding of the group FullPermissionGroup with a reason',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'GROUP_ALL_INSTANCES|FullPermissionGroup',
                        kind: 'SKIP',
                        params: { reason: 'Accepted for the test suite.' },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.record.success).eql(true);
                        const f = _.find(resp.data.report.findings, { key: 'GROUP_ALL_INSTANCES|FullPermissionGroup' });
                        expect(f.status).eql('SKIPPED');
                        expect(f.statusNote).eql('Accepted for the test suite.');
                        expect(resp.data.report.skipped['GROUP_ALL_INSTANCES|FullPermissionGroup'].reason).eql('Accepted for the test suite.');
                        expect(resp.data.report.summary.skipped).greaterThan(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 3453,
                    Id: '23',
                    TestName: 'A new scan keeps the skip and leaves it out of the score',
                    Url: '/sites/am-security-reports/$admin_path/scan',
                    Body: { includeLiveCatalog: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const f = _.find(resp.data.findings, { key: 'GROUP_ALL_INSTANCES|FullPermissionGroup' });
                        expect(f.status).eql('SKIPPED');
                        expect(f.statusNote).eql('Accepted for the test suite.');
                        expect(resp.data.summary.skipped).greaterThan(0);
                        expect(resp.data.history.length).greaterThan(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 3454,
                    Id: '24',
                    TestName: 'Action : take the skip back',
                    Url: '/sites/am-security-reports/$admin_path/action',
                    Body: {
                        findingKey: 'GROUP_ALL_INSTANCES|FullPermissionGroup',
                        kind: 'UNSKIP',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.find(resp.data.report.findings, { key: 'GROUP_ALL_INSTANCES|FullPermissionGroup' }).status).eql('OPEN');
                        expect(resp.data.report.skipped['GROUP_ALL_INSTANCES|FullPermissionGroup']).to.not.exist;
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'What API Maker already refuses',
                },
                {
                    No: 3455,
                    Id: '25',
                    TestName: 'Deep populate into a collection the group does not grant is refused by API Maker itself',
                    Method: 'get',
                    QueryParams: {
                        limit: 5,
                        deep: [{
                            s_key: 'customer_id',
                            t_col: 'customers',
                            t_key: 'customer_id',
                        }],
                    },
                    Headers: { 'x-am-user-authorization': '' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        testGlobals.token = this.temp['secAppToken'];
                        test.Headers['x-am-user-authorization'] = this.temp['secPerson1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.errors)).contain('not having access');`,
                    // @formatter:on
                },
                {
                    TestName: 'Export, live catalog and the git files',
                },
                {
                    No: 3462,
                    Id: '31',
                    TestName: 'Export the report as markdown',
                    Url: '/sites/am-security-reports/$admin_path/export',
                    Body: { format: 'md' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.fileName).match(/^api-security-report-\\d{4}-\\d{2}-\\d{2}\\.md$/);
                        expect(resp.data.content).contain('# API Security Report');
                        expect(resp.data.content).contain('## Findings');
                        expect(resp.data.content).contain('## Actions taken from the page');
                    `,
                    // @formatter:on
                },
                {
                    No: 3463,
                    Id: '32',
                    TestName: 'Export the report as yaml',
                    Url: '/sites/am-security-reports/$admin_path/export',
                    Body: { format: 'yaml' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.fileName).match(/\\.yaml$/);
                        expect(resp.data.content).contain('findings:');
                        expect(resp.data.content).to.not.match(/^user:/m); // the owner of the document stays out of the export.
                    `,
                    // @formatter:on
                },
                {
                    No: 3464,
                    Id: '33',
                    TestName: 'A scan with the live catalog lists the databases of the reachable instances',
                    Url: '/sites/am-security-reports/$admin_path/scan',
                    Body: { includeLiveCatalog: true },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.scope.liveCatalog).eql(true);
                        const mongo = _.find(resp.data.scope.instances, { name: ST.g.instances.mongodb.name });
                        expect(mongo.reachable).eql(true);
                        expect(mongo.databases).include('inventory');
                        expect(resp.data.scope.collections).greaterThan(0);
                        expect(resp.data.settings.includeLiveCatalog).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 3465,
                    Id: '34',
                    TestName: 'The current report is returned without a new scan',
                    Url: '/sites/am-security-reports/$admin_path/report',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql('API Security Report');
                        expect(resp.data.scope.liveCatalog).eql(true);
                        expect(resp.data.actionLog.length).greaterThan(3);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Automatic scans : the status, the settings and one cycle at a time (the loop itself needs a local client, see SecurityAutoScanUtils.test.ts)',
                },
                {
                    No: 3466,
                    Id: '34A',
                    TestName: 'Status : no local client connected, automatic scans on by default, nothing about commits : the backend commits nothing',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-status',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.localClientConnected).eql(false);
                        expect(resp.data.autoScan).eql(true);
                        expect(resp.data.autoCommit).to.not.exist;
                        expect(resp.data.gitConfigured).to.not.exist;
                        expect(resp.data.pace.factor).eql(100);
                        expect(resp.data.pace.minIntervalMs).eql(60000);
                        expect(resp.data.pace.maxIntervalMs).eql(1800000);
                    `,
                    // @formatter:on
                },
                {
                    No: 3467,
                    Id: '34B',
                    TestName: 'Settings : the switch of the automatic commits is gone, what asks for it is not kept, the other settings stay as they are',
                    Url: '/sites/am-security-reports/$admin_path/settings',
                    Body: { autoCommit: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.settings.autoCommit).to.not.exist;
                        expect(resp.data.settings.autoScan).eql(true);
                        expect(resp.data.settings.includeLiveCatalog).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 3468,
                    Id: '34B1',
                    TestName: 'Settings : the live catalog off for the cycles below (a shared database server gets tables on its own, between two scans)',
                    Url: '/sites/am-security-reports/$admin_path/settings',
                    Body: { includeLiveCatalog: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.settings.includeLiveCatalog).eql(false);
                    `,
                    // @formatter:on
                },
                {
                    No: 3469,
                    Id: '34B2',
                    TestName: 'A scan with the settings of the report : the account alone',
                    Url: '/sites/am-security-reports/$admin_path/scan',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.scope.liveCatalog).eql(false);
                        expect(resp.data.scope.collectionsFromLiveCatalog).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 3470,
                    Id: '34C',
                    TestName: 'One forced cycle : the account was just scanned, so the report is unchanged and the state records the run',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-run',
                    Body: { force: true },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.outcome, resp.data.message).eql('UNCHANGED');
                        expect(resp.data.state.runs).greaterThan(0);
                        expect(resp.data.state.lastOutcome).eql('UNCHANGED');
                        expect(resp.data.state.lastRunAt).to.exist;
                        expect(resp.data.state.nextRunAt).to.exist;
                        expect(resp.data.state.lastDurationMs).to.be.a('number');
                        expect(resp.data.report.autoScan.lastOutcome).eql('UNCHANGED');
                        expect(resp.data.state.commit, 'a cycle commits nothing').to.not.exist;
                        this.temp['secAutoRuns'] = resp.data.state.runs;
                    `,
                    // @formatter:on
                },
                {
                    No: 3471,
                    Id: '34D',
                    TestName: 'A cycle without a change of the inputs scans nothing',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-run',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.outcome, resp.data.message).eql('NO_INPUT_CHANGE');
                        expect(resp.data.state.runs).eql(this.temp['secAutoRuns']);
                        expect(resp.data.state.lastCheckedAt).to.exist;
                    `,
                    // @formatter:on
                },
                {
                    No: 3472,
                    Id: '34E',
                    TestName: 'A group with allSystemApis appears in the account',
                    Url: '/sites/groups',
                    Body: {
                        name: 'sec_report_auto',
                        user: '',
                        active: true,
                        apisRegex: {
                            allInstances: false,
                            allDatabases: false,
                            allCollections: false,
                            allInstanceApis: false,
                            allFields: true,
                            allCustomApis: false,
                            allSystemApis: true,
                            allWebSocketEvents: false,
                        },
                        queryParams: {
                            instanceNames: [],
                            databaseNames: [],
                            collectionNames: [],
                            supportedApiNames: [],
                            fields: [],
                            customApiNames: [],
                            systemApiNames: [],
                            webSocketEventNames: [],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secAutoGroupId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3473,
                    Id: '34F',
                    TestName: 'The next cycle sees the change in the inputs, scans, and the report changes',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-run',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.outcome, resp.data.message).eql('CHANGED');
                        expect(resp.data.state.runs).eql(this.temp['secAutoRuns'] + 1);
                        expect(resp.data.state.changedRuns).greaterThan(0);
                        expect(resp.data.state.lastChangeAt).to.exist;
                        const f = _.find(resp.data.report.findings, { key: 'GROUP_UNUSED|sec_report_auto' });
                        expect(f, 'the new group is in the report').to.exist;
                        expect(f.status).eql('OPEN');
                        expect(_.find(f.actions, { kind: 'DELETE_GROUP' }).isRecommended).eql(true);
                        // Nobody has it : what it would open is told with it, and is no finding of its own.
                        expect(resp.data.report.findings.filter(o => o.status === 'OPEN' && o.target.groupName === 'sec_report_auto')).to.have.length(1);
                        expect(resp.data.report.generatedBy).eql('Automatic scan (local client connected)');
                        expect(resp.data.message).contain('The report changed');
                    `,
                    // @formatter:on
                },
                {
                    No: 3474,
                    Id: '34G',
                    TestName: 'Remove the group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['secAutoGroupId'];`,
                    // @formatter:on
                },
                {
                    No: 3475,
                    Id: '34H',
                    TestName: 'The next cycle sees the deletion : the finding is fixed',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-run',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.outcome, resp.data.message).eql('CHANGED');
                        const f = _.find(resp.data.report.findings, { key: 'GROUP_UNUSED|sec_report_auto' });
                        expect(f.status).eql('FIXED');
                    `,
                    // @formatter:on
                },
                {
                    No: 3476,
                    Id: '34I',
                    TestName: 'Settings : automatic scans off',
                    Url: '/sites/am-security-reports/$admin_path/settings',
                    Body: { autoScan: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.settings.autoScan).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 3477,
                    Id: '34J',
                    TestName: 'A cycle does nothing while the scans are off',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-run',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.outcome).eql('DISABLED');
                        expect(resp.data.state.lastOutcome).eql('DISABLED');
                    `,
                    // @formatter:on
                },
                {
                    No: 3478,
                    Id: '34K',
                    TestName: 'The status reflects the switches and the last outcome',
                    Url: '/sites/am-security-reports/$admin_path/auto-scan-status',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.autoScan).eql(false);
                        expect(resp.data.state.lastOutcome).eql('DISABLED');
                    `,
                    // @formatter:on
                },
                {
                    No: 3479,
                    Id: '34L',
                    TestName: 'Settings : automatic scans back on ; a value which is not a boolean is ignored',
                    Url: '/sites/am-security-reports/$admin_path/settings',
                    Body: {
                        autoScan: true,
                        includeLiveCatalog: 'yes',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.settings.autoScan).eql(true);
                        expect(resp.data.settings.includeLiveCatalog, 'stays as 34B1 left it').eql(false);
                    `,
                    // @formatter:on
                },
                {
                    No: 3480,
                    Id: '34M',
                    TestName: 'The state of the automatic scans, the digest and the settings stay out of the export',
                    Url: '/sites/am-security-reports/$admin_path/export',
                    Body: { format: 'json' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const obj = JSON.parse(resp.data.content);
                        expect(obj.autoScan).to.not.exist;
                        expect(obj.digest).to.not.exist;
                        expect(obj.settings).to.not.exist;
                        expect(obj.findings.length).greaterThan(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 3481,
                    Id: '35',
                    TestName: 'Scan the account of John (git enabled)',
                    Url: '/sites/am-security-reports/$john_path/scan',
                    Body: { includeLiveCatalog: false },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('API Security Report');`,
                    // @formatter:on
                },
                {
                    No: 3482,
                    Id: '36',
                    TestName: 'The report of John is its own document : one report per account, nothing of the test admin leaks into it',
                    Url: '/sites/am-security-reports/$john_path/report',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.user.toString()).eql(ST.g.adminUserJohn._id.toString());
                        expect(resp.data.scope.instances.length).eql(0);
                        expect(_.find(resp.data.findings, f => f.key === 'ROW_SCOPE_MISSING|mongodb:inventory:orders')).eql(undefined);
                    `,
                    // @formatter:on
                },
                ...hookFixes(),
                ...codeScanRows(),
                ...fixedFilterRows(),
                ...groupAndSystemApiRows(),
                ...rowSettingsRows(),
                ...unusedGroupAndPublicApiRows(),
                {
                    TestName: 'Cleanup',
                },
                {
                    No: 3483,
                    Id: '37',
                    TestName: 'Remove the row scoping hook document of orders',
                    Url: '/sites/collection-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['secHookDocId'];`,
                    // @formatter:on
                },
                {
                    No: 3484,
                    Id: '38',
                    TestName: 'Find the collection settings of orders',
                    Url: '/sites/instance-api-settings/query',
                    Body: {
                        find: {
                            instanceName: 'mongodb',
                            databaseName: 'inventory',
                            collectionName: 'orders',
                            apiId: '__COLLECTION_SETTINGS__',
                            user: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].authProviders).eql(['customers_token']);
                        this.temp['secSettingsId'] = resp.data[0]._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3485,
                    Id: '39',
                    TestName: 'Remove the collection settings of orders',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['secSettingsId'];`,
                    // @formatter:on
                },
                {
                    No: 3486,
                    Id: '40',
                    TestName: 'Remove the order saved by the test',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + '/' + this.temp['secNewOrderId'];`,
                    // @formatter:on
                },
                {
                    No: 5455,
                    Id: '40A',
                    TestName: 'Remove the order saved through the hooks',
                    Params: '/query/delete',
                    Body: { find: { id: { $in: [990002, 990031] } } },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 5456,
                    Id: '40B',
                    TestName: 'None of them is left',
                    Method: 'get',
                    QueryParams: { find: JSON.stringify({ id: { $in: [990002, 990031] } }), limit: 100 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 3487,
                    Id: '41',
                    TestName: 'Remove the API user',
                    Url: '/sites/api-users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['secApiUserId'];`,
                    // @formatter:on
                },
                {
                    No: 3488,
                    Id: '42',
                    TestName: 'Remove the group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['secGroupId'];`,
                    // @formatter:on
                },
                {
                    No: 3489,
                    Id: '43',
                    TestName: 'Orders are open again for the full permission API user (the sheet leaves nothing behind)',
                    Method: 'get',
                    QueryParamsStr: 'limit=100',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.uniq(_.map(resp.data, 'customer_id')).length).greaterThan(1);`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
