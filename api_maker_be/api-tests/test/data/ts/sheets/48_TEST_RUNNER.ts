import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';
import { TEST_CASE_MOCK_METHODS } from '../../../../src/app/enums/shared/ETestCaseMockMethods';

/**
 * The runner of the test cases (TestCaseRunUtils) through its routes and through the socket of the local client :
 * the plan, the results of every kind of test (mocks written in code, mocks of the document, a custom API run inside
 * a test, a file which can not load), the coverage of the run, filters, bail, cancellations, the last run and clearing it.
 * Every item is prefixed "TR_" so the runs only take what this sheet made.
 */
const data: ISheetFileFormat = {
    name: 'TEST RUNNER',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 3176,
                    Id: '1',
                    TestName: 'Save the utility class TestRunnerCalc',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4075']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_util_id'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3177,
                    Id: '2',
                    TestName: 'Save the custom API trCounter',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4076']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_api_id'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3178,
                    Id: '3',
                    TestName: 'Save the test case TR_A (custom API, a failing test on purpose)',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4077']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_tc_a'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3179,
                    Id: '4',
                    TestName: 'Save the test case TR_B (every method which can be mocked)',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4078']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_tc_b'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3180,
                    Id: '5',
                    TestName: 'Save the test case TR_C (can not load)',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4079']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_tc_c'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3181,
                    Id: '6',
                    TestName: 'Save the test case TR_D (mocks of the document)',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4080']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_tc_d'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 4816,
                    Id: '6.1',
                    TestName: 'Save the test case MOCKS_E (errors, times, functions, conditions inside objects, mocks of the document which fail)',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4085']();`,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_tc_mocks'] = resp.data._id;`,
                    Validate: `
                        expect(resp.data.mocks.map(mock => mock.times)).eql([1, undefined]);
                        expect(resp.data.mocks[1].mockReturnType).eql('error');
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 4817,
                    Id: '6.2',
                    TestName: 'Run MOCKS_E : every mock answers as it says, every test passes',
                    Url: '/sites/am-test-cases/$admin_path/run',
                    Body: { runId: 'sheet-run-mocks', filter: 'MOCKS_E', coverage: false },
                    Headers: { 'x-am-sandbox-timeout': 120000 },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        const run = resp.data;
                        expect(run.plan.map(item => item.name)).eql(['MOCKS_E']);
                        const failed = run.results[0].smallTestCases.filter(test => !test.testCasePass).map(test => test.name + ' : ' + test.message);
                        expect(failed).eql([]);
                        expect(run.results[0].smallTestCases.length).eql(5);
                        expect(run.status).eql('PASSED');
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3182,
                    Id: '7',
                    TestName: 'Run every TR_ test case with coverage',
                    Url: '/sites/am-test-cases/$admin_path/run',
                    Body: {
                        runId: 'sheet-run-1',
                        filter: 'TR_',
                        coverage: true,
                        source: 'BROWSER',
                    },
                    Headers: { 'x-am-sandbox-timeout': 120000 },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        const run = resp.data;
                        expect(run.runId).eql('sheet-run-1');
                        expect(run.status).eql('FAILED');
                        expect(run.source).eql('BROWSER');
                        expect(run.plan.map(item => item.name)).eql(['TR_A', 'TR_B', 'TR_C', 'TR_D']);
                        expect(run.plan[0].smallTests).eql(['runs the api with a mock', 'the api throws', 'utility class branch', 'a failing assertion']);
                        expect(run.plan[0].target).eql('trCounter');
                        expect(run.plan[1].smallTests.length).eql(${TEST_CASE_MOCK_METHODS.length});
                        expect(run.plan[2].planError).contains('Cannot find module');
                        expect(run.plan[2].smallTests).eql([]);
                        expect(run.plan[3].target).eql('TestRunnerCalc');

                        const byName = {};
                        for (const item of run.results) byName[item.name] = item;
                        expect(Object.keys(byName).sort()).eql(['TR_A', 'TR_B', 'TR_C', 'TR_D']);

                        const a = byName['TR_A'];
                        expect(a.testCasePass).eql(false);
                        expect(a.smallTestCases.map(t => t.testCasePass)).eql([true, true, true, false]);
                        expect(a.smallTestCases[0].codeMocks).eql(['SCHEMA_GET_ALL']);
                        expect(a.smallTestCases[3].message).contains('Expected values to be strictly equal');
                        expect(String(a.smallTestCases[3].expected)).eql('2');
                        expect(String(a.smallTestCases[3].actual)).eql('1');
                        expect(JSON.stringify(a.smallTestCases[3].stack)).contains('MainSandbox.ts');
                        expect(a.logs).contains('trCounter rows 3');
                        expect(a.durationMS).to.be.a('number');

                        const b = byName['TR_B'];
                        expect(b.testCasePass).eql(true);
                        expect(b.smallTestCases.length).eql(${TEST_CASE_MOCK_METHODS.length});
                        expect(b.smallTestCases.filter(t => !t.testCasePass).map(t => t.name + ' : ' + t.message)).eql([]);

                        expect(byName['TR_C'].testCasePass).eql(false);
                        expect(byName['TR_C'].message).contains('Cannot find module');
                        expect(byName['TR_C'].smallTestCases).eql([]);

                        const d = byName['TR_D'];
                        expect(d.smallTestCases.filter(t => !t.testCasePass).map(t => t.name + ' : ' + t.message)).eql([]);
                        expect(d.testCasePass).eql(true);

                        expect(run.summary.testCases).eql(4);
                        expect(run.summary.testCasesFailed).eql(2);
                        expect(run.summary.total).eql(4 + ${TEST_CASE_MOCK_METHODS.length} + 4);
                        expect(run.summary.failed).eql(1);
                        expect(run.summary.passed).eql(run.summary.total - 1);
                        expect(run.summary.durationMS).to.be.a('number');

                        // The coverage : the custom API run inside the test, the utility class, the test files.
                        const coverage = run.coverage;
                        expect(coverage.warnings.filter(w => w.indexOf('not available') >= 0)).eql([]);
                        const paths = coverage.files.map(f => f.path);
                        expect(paths).contains('src/custom_apis/trCounter/trCounter.ts');
                        expect(paths).contains('src/utility_classes/utils---TestRunnerCalc/TestRunnerCalc.ts');
                        expect(paths).contains('src/test_cases/TR_A/TR_A.ts');
                        expect(paths).contains('src/test_cases/TR_B/TR_B.ts');
                        expect(paths).contains('src/test_cases/TR_D/TR_D.ts');

                        const api = coverage.files.find(f => f.path === 'src/custom_apis/trCounter/trCounter.ts');
                        expect(api.kind).eql('CUSTOM_API');
                        expect(api.lines['5']).to.be.above(0); // the getAll
                        expect(api.lines['8']).to.be.above(0); // throw : ran once, in "the api throws"
                        expect(api.lines['10']).to.be.above(0); // the return
                        expect(api.totals.covered).eql(api.totals.lines);

                        const util = coverage.files.find(f => f.path === 'src/utility_classes/utils---TestRunnerCalc/TestRunnerCalc.ts');
                        expect(util.kind).eql('UTILITY_CLASS');
                        expect(util.name).eql('utils/TestRunnerCalc');
                        expect(util.lines['4']).to.be.above(0); // return 'negative' : Calc.sign(-1) in TR_A
                        expect(util.lines['6']).to.be.above(0); // return 'positive' : the api
                        expect(util.lines['10']).eql(0); // return 'never' : nothing calls unused()
                        expect(util.totals.covered).to.be.below(util.totals.lines);

                        const testA = coverage.files.find(f => f.path === 'src/test_cases/TR_A/TR_A.ts');
                        expect(testA.kind).eql('TEST_CASE');
                        expect(testA.totals.lines).to.be.above(5);
                        expect(coverage.totals.lines).to.be.above(0);
                        expect(coverage.totals.percent).to.be.above(0);
                        expect(coverage.totals.percent).to.be.below(100);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3183,
                    Id: '8',
                    TestName: 'Run TR_D and TR_B by ids, in that order, without coverage',
                    Url: '/sites/am-test-cases/$admin_path/run',
                    Body: {
                        runId: 'sheet-run-2',
                        testCaseIds: [],
                        coverage: false,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.testCaseIds = [this.temp['tr_tc_d'], this.temp['tr_tc_b'], 'unknown-id'];
                    `,
                    Validate: `
                        expect(resp.data.status).eql('PASSED');
                        expect(resp.data.plan.map(item => item.name)).eql(['TR_D', 'TR_B']);
                        expect(resp.data.results.map(item => item.testCasePass)).eql([true, true]);
                        expect(resp.data.coverage).eql(undefined);
                        expect(resp.data.summary.failed).eql(0);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3184,
                    Id: '9',
                    TestName: 'Run with bail : stops after TR_A',
                    Url: '/sites/am-test-cases/$admin_path/run',
                    Body: {
                        runId: 'sheet-run-3',
                        filter: 'tr_',
                        bail: true,
                        coverage: false,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.status).eql('FAILED');
                        expect(resp.data.plan.length).eql(4);
                        expect(resp.data.results.map(item => item.name)).eql(['TR_A']);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3185,
                    Id: '10',
                    TestName: 'The last run is the bail run',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.running).eql(false);
                        expect(resp.data.last.runId).eql('sheet-run-3');
                        expect(resp.data.last.results.map(item => item.name)).eql(['TR_A']);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3186,
                    Id: '11',
                    TestName: 'The route of before still answers the results of the selected test cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['tr_tc_d']);
                    `,
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0]._id).eql(this.temp['tr_tc_d']);
                        expect(resp.data[0].testCasePass).eql(true);
                        expect(resp.data[0].smallTestCases.length).eql(4);
                        expect(resp.data[0].smallTestCases[0].testCasePass).eql(true);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3187,
                    Id: '12',
                    TestName: 'A wrong user path',
                    Url: '/sites/am-test-cases/no-such-path/run',
                    Body: { coverage: false },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Invalid user path');`,
                    // @formatter:on
                },
                {
                    No: 3188,
                    Id: '13',
                    TestName: 'Save three slow test cases, for the cancellations',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `[require('../data/ts/Body4').default['4081']('TR_S1'), require('../data/ts/Body4').default['4081']('TR_S2'), require('../data/ts/Body4').default['4081']('TR_S3')]`,
                    PreHook: `for (const item of body) item.user = ST.g.adminUser._id.toString();`,
                    PostHook: `this.temp['tr_slow_ids'] = resp.data.map(item => item._id);`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3189,
                    Id: '14',
                    TestName: 'Cancel a run from the route while it runs',
                    Url: '/sites/am-test-cases/$admin_path/run/sheet-cancel/cancel',
                    Body: {},
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        const runUrl = 'http://127.0.0.1:' + S.am.port + '/api/sites/am-test-cases/' + ST.g.adminUser.apiPath + '/run';
                        this.temp['tr_cancel_run'] = ST.ML.m.TestUtils.commonSitesApiServiceCall('POST', runUrl, undefined, undefined, undefined, { runId: 'sheet-cancel', filter: 'TR_S', coverage: false }, undefined, 120000, false, true);
                        await new Promise(resolve => setTimeout(resolve, 2500)); // the plan is done, the first slow file is running.
                    `,
                    Validate: `
                        expect(resp.data.cancelled).eql(true);
                        expect(resp.data.wasRunningHere).eql(true);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3190,
                    Id: '15',
                    TestName: 'The cancelled run stopped after the file it was in',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        this.temp['tr_cancel_result'] = await this.temp['tr_cancel_run'];
                    `,
                    Validate: `
                        const run = this.temp['tr_cancel_result'];
                        expect(run.runId).eql('sheet-cancel');
                        expect(run.status).eql('CANCELLED');
                        expect(run.plan.length).eql(3);
                        expect(run.results.length).to.be.below(3);
                        expect(run.results.length).to.be.above(0);
                        expect(resp.data.last.runId).eql('sheet-cancel');
                        expect(resp.data.last.status).eql('CANCELLED');
                        delete this.temp['tr_cancel_run'];
                        delete this.temp['tr_cancel_result'];
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                 {
                    No: 3191,
                    Id: '16',
                    TestName: 'Create a sync token, like the profile page does',
                    Url: '/sites/local-client-sync-tokens',
                    Body: {
                        syncToken: '',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.syncToken = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('tr-sync-token-0123456789', S.ML.m.GeneralUtils.getCommunicationSecretAM());
                    `,
                    PostHook: `this.temp['tr_sync_token_id'] = resp.data._id;`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
               {
                    No: 3192,
                    Id: '17',
                    TestName: 'npm run test : the run of the local client over its socket, step by step',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        const runOnSocket = (runId, testRunOptions, onProgress) => new Promise((resolve, reject) => {
                            const ws = new WebSocket('ws://127.0.0.1:' + S.am.port + '?authTokenInfo=ws-local-client-sync&authorization=tr-sync-token-0123456789&user-path=' + ST.g.adminUser.apiPath);
                            const events = [];
                            const timer = setTimeout(() => { ws.close(); reject(new Error('The run on the socket did not finish in time.')); }, 120000);
                            ws.onerror = () => { clearTimeout(timer); reject(new Error('The socket failed.')); };
                            ws.onmessage = (event) => {
                                const message = JSON.parse(event.data);
                                if (message.type === 'CONNECTED') ws.send(JSON.stringify({ objType: 'REGISTER', onEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS' }] }));
                                else if (message.type === 'REGISTER') {
                                    if (!message.response?.validOnEvents?.length) { clearTimeout(timer); ws.close(); reject(new Error('The socket was not registered : ' + JSON.stringify(message))); return; }
                                    ws.send(JSON.stringify({ objType: 'LC_DATA_REQ_RES', localClientWSReqRes: { eventType: 'LC_RUN_TEST_CASES', testRunOptions: { runId, ...testRunOptions } } }));
                                } else if (message.type === 'LC_DATA_REQ_RES' && message.response?.eventType === 'LC_TEST_RUN_PROGRESS') {
                                    events.push(message.response.eventData);
                                    if (onProgress) onProgress(message.response.eventData, ws);
                                } else if (message.type === 'LC_DATA_REQ_RES' && message.response?.eventType === 'LC_TEST_RUN_FINISHED') {
                                    clearTimeout(timer);
                                    ws.close();
                                    resolve({ events, result: message.response.eventData, errors: message.errors });
                                }
                            };
                        });
                        this.temp['tr_run_on_socket'] = runOnSocket;
                        this.temp['tr_ws'] = await runOnSocket('sheet-ws', { filter: 'TR_D', coverage: true }, null);
                    `,
                    Validate: `
                        const ws = this.temp['tr_ws'];
                        expect(ws.errors).eql(undefined);
                        expect(ws.events.map(e => e.eventType)).eql(['PLAN', 'TEST_CASE_STARTED', 'TEST_CASE_FINISHED', 'FINISHED']);
                        expect(ws.events[0].plan.map(item => item.name)).eql(['TR_D']);
                        expect(ws.events[0].totalSmallTests).eql(4);
                        expect(ws.events[2].result.testCasePass).eql(true);
                        expect(ws.events[2].done).eql(4);
                        expect(ws.events[3].status).eql('PASSED');
                        expect(ws.events[3].summary.passed).eql(4);
                        expect(ws.events[3].coverage.files.map(f => f.path)).contains('src/test_cases/TR_D/TR_D.ts');
                        for (const event of ws.events) expect(event.runId).eql('sheet-ws');
                        expect(ws.result.runId).eql('sheet-ws');
                        expect(ws.result.status).eql('PASSED');
                        expect(ws.result.source).eql('LOCAL_CLIENT');
                        expect(ws.result.coverage.totals.lines).to.be.above(0);
                        expect(resp.data.last.runId).eql('sheet-ws');
                        delete this.temp['tr_ws'];
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3193,
                    Id: '18',
                    TestName: 'Ctrl+C : the local client cancels its run over the socket',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        this.temp['tr_ws_cancel'] = await this.temp['tr_run_on_socket']('sheet-ws-cancel', { filter: 'TR_S', coverage: false }, (progress, ws) => {
                            if (progress.eventType === 'TEST_CASE_STARTED' && progress.index === 0) ws.send(JSON.stringify({ objType: 'LC_DATA_REQ_RES', localClientWSReqRes: { eventType: 'LC_CANCEL_TEST_RUN', runId: 'sheet-ws-cancel' } }));
                        });
                    `,
                    Validate: `
                        const ws = this.temp['tr_ws_cancel'];
                        expect(ws.result.status).eql('CANCELLED');
                        expect(ws.result.plan.length).eql(3);
                        expect(ws.result.results.length).eql(1);
                        expect(resp.data.last.runId).eql('sheet-ws-cancel');
                        delete this.temp['tr_ws_cancel'];
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3194,
                    Id: '19',
                    TestName: 'A local client which goes away : its run stops',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    RetryTillMillis: 30000,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        if (!this.temp['tr_ws_closed']) {
                            this.temp['tr_ws_closed'] = true;
                            this.temp['tr_run_on_socket']('sheet-ws-closed', { filter: 'TR_S', coverage: false }, (progress, ws) => {
                                if (progress.eventType === 'TEST_CASE_STARTED' && progress.index === 0) ws.close();
                            }).catch(() => undefined);
                        }
                    `,
                    Validate: `
                        expect(resp.data.last.runId).eql('sheet-ws-closed');
                        expect(resp.data.last.status).eql('CANCELLED');
                        expect(resp.data.last.results.length).to.be.below(3);
                        delete this.temp['tr_ws_closed'];
                        delete this.temp['tr_run_on_socket'];
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3195,
                    Id: '20',
                    TestName: 'Run TR_D with coverage, to clear it next',
                    Url: '/sites/am-test-cases/$admin_path/run',
                    Body: {
                        runId: 'sheet-clear',
                        filter: 'TR_D',
                        coverage: true,
                    },
                    Headers: { 'x-am-sandbox-timeout': 120000 },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.status).eql('PASSED');
                        expect(resp.data.coverage.files.length).to.be.above(0);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3196,
                    Id: '21',
                    TestName: 'Clear the coverage of the last run',
                    Url: '/sites/am-test-cases/$admin_path/run/last/coverage',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.cleared).eql(true);
                        expect(resp.data.coverageOnly).eql(true);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3197,
                    Id: '22',
                    TestName: 'The last run keeps its results, without its coverage',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.last.runId).eql('sheet-clear');
                        expect(resp.data.last.coverage).eql(undefined);
                        expect(resp.data.last.results.map(item => item.name)).eql(['TR_D']);
                        expect(resp.data.last.summary.passed).eql(4);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3198,
                    Id: '23',
                    TestName: 'Clearing the coverage again clears nothing',
                    Url: '/sites/am-test-cases/$admin_path/run/last/coverage',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `expect(resp.data.cleared).eql(false);`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3199,
                    Id: '24',
                    TestName: 'Clearing is refused while a run is going on',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        const runUrl = 'http://127.0.0.1:' + S.am.port + '/api/sites/am-test-cases/' + ST.g.adminUser.apiPath + '/run';
                        this.temp['tr_clear_busy'] = ST.ML.m.TestUtils.commonSitesApiServiceCall('POST', runUrl, undefined, undefined, undefined, { runId: 'sheet-clear-busy', filter: 'TR_S1', coverage: false }, undefined, 120000, false, true);
                        await new Promise(resolve => setTimeout(resolve, 1000)); // the slow file is running.
                    `,
                    Validate: `expect(resp.errors[0].message).contains('going on');`,
                    PostHook: `
                        const run = await this.temp['tr_clear_busy'];
                        expect(run.runId).eql('sheet-clear-busy');
                        delete this.temp['tr_clear_busy'];
                    `,
                    // @formatter:on
                },
                {
                    No: 3200,
                    Id: '25',
                    TestName: 'Clear the last run, its results and its coverage',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.cleared).eql(true);
                        expect(resp.data.coverageOnly).eql(false);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3201,
                    Id: '26',
                    TestName: 'No last run any more',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.last).eql(null);
                        expect(resp.data.running).eql(false);
                    `,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3202,
                    Id: '27',
                    TestName: 'Clearing again clears nothing',
                    Url: '/sites/am-test-cases/$admin_path/run/last',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `expect(resp.data.cleared).eql(false);`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3203,
                    Id: '28',
                    TestName: 'Delete the slow test cases',
                    Url: '/sites/am-test-cases/query/delete',
                    Body: { find: {} },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find = { _id: { $in: this.temp['tr_slow_ids'] }, user: ST.g.adminUser._id.toString() };`,
                    PostHook: `delete this.temp['tr_slow_ids'];`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3204,
                    Id: '29',
                    TestName: 'Delete the test cases TR_A, TR_B, TR_C, TR_D and MOCKS_E',
                    Url: '/sites/am-test-cases/query/delete',
                    Body: { find: {} },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find = { _id: { $in: [this.temp['tr_tc_a'], this.temp['tr_tc_b'], this.temp['tr_tc_c'], this.temp['tr_tc_d'], this.temp['tr_tc_mocks']] }, user: ST.g.adminUser._id.toString() };`,
                    PostHook: `for (const key of ['tr_tc_a', 'tr_tc_b', 'tr_tc_c', 'tr_tc_d', 'tr_tc_mocks']) delete this.temp[key];`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3205,
                    Id: '30',
                    TestName: 'Delete the custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['tr_api_id']);`,
                    PostHook: `delete this.temp['tr_api_id'];`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3206,
                    Id: '31',
                    TestName: 'Delete the utility class',
                    Url: '/sites/utility-classes/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['tr_util_id']);`,
                    PostHook: `delete this.temp['tr_util_id'];`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3207,
                    Id: '32',
                    TestName: 'Delete the sync token',
                    Url: '/sites/local-client-sync-tokens/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['tr_sync_token_id']);`,
                    PostHook: `delete this.temp['tr_sync_token_id'];`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
            ],
        },
    ],
};

export default data;
