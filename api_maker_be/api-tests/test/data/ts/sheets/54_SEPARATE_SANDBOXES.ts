import { ISheetFileFormat, ISheetFileTestRow } from '../../../interfaces/ISheetFileFormat';

/**
 * What every row which calls a custom API of the sheet again does : a call with these headers, its answer. It goes as
 * the page of API testing of the admin panel sends it (inside the encrypted channel of the panel) : `x-am-meta`, which
 * says the ports of the sandboxes, is answered to the panel only.
 */
const CALL = `
    const call = async (headers) => {
        const answer = await require('./PanelChannel').default.send('POST', finalUrl, { ...test.Headers, ...headers }, '{}', 600000);
        return answer.body;
    };
    const portsOf = (said) => ((said.meta || {}).runBy || []).map((by) => by.port);
    const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
`;

/** The message of a group whose custom APIs say otherwise than each other. */
const SHARED = 'the custom APIs of a group share its sandboxes, and so what they are made of. Name it in one of them only, or the same in each.';

/** A row which saves a custom API of the sheet, keeps its id for the end of the sheet, and checks its name. */
function save(no: number, id: string, testName: string, body: string, name: string): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/functions',
        Body: body,
        StatusCode: 200,
        Success: true,
        PreHook: `body.user = ST.g.adminUser._id.toString();`,
        Validate: `expect(resp.data.name).eql('${name}');`,
        PostHook: `this.temp['sep_ids'] = [...(this.temp['sep_ids'] || []), resp.data._id];`,
    };
}

/** A row which saves a custom API the server refuses, with these words. */
function refused(no: number, id: string, testName: string, name: string, separate: string, message: string, startsWith = false): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/sites/functions',
        Body: `require('../data/ts/Body11').default.api('${name}', ${JSON.stringify(separate)});`,
        StatusCode: 400,
        Success: false,
        PreHook: `body.user = ST.g.adminUser._id.toString();`,
        Validate: startsWith
            ? `expect(resp.errors[0].message.startsWith(${JSON.stringify(message)}), resp.errors[0].message).eql(true);`
            : `expect(resp.errors[0].message).eql(${JSON.stringify(message)});`,
    };
}

/** A call of the custom API which keeps as many MB as its body asks, in a runner of 384 MB (`isTooMuch` : it says so). */
function keeps(no: number, id: string, testName: string, mb: number, isTooMuch = false): ISheetFileTestRow {
    return {
        No: no,
        Id: id,
        TestName: testName,
        Url: '/custom-api/$admin_path/sep_memory',
        Body: { mb },
        StatusCode: isTooMuch ? 500 : 200,
        Success: !isTooMuch,
        RetryTillMillis: isTooMuch ? undefined : 240000,
        PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
        Validate: isTooMuch
            ? `expect(resp.errors[0].message).eql('The code ran out of memory : a runner of its sandbox may take 384 MB. Give it more in Sandbox Settings, on the tab Resources, or keep less in memory at a time.');`
            : `expect(resp.data).eql({ kept: ${mb}, sandboxMb: 512, runnerMb: 384 });`,
    };
}

/**
 * Separate sandboxes of custom APIs (`separateSandboxSettings`), and the packages of the Sandbox Settings for code on the
 * machine of the server (`runOnNativeProcess`) :
 *
 * - a group on Bun runs Bun in the version of the group (whatever version of Node.js the account runs), in the image of
 *   its Dockerfile, with the packages of every custom API of the group ; the custom APIs of a group, and the hooks of
 *   their versions, run in the same sandbox ; a caller who asks (`x-am-meta`) is told the group ;
 * - what can not be made, or says otherwise than the group, is refused in words when it is saved ;
 * - the sandbox count of a group, and `x-am-run-in-sandbox` among its sandboxes ; its restart (`autoRestart`), without
 *   a call failing ;
 * - code on the machine of the server runs on the runtime of its group, with the packages of its group, else with the
 *   packages of the Sandbox Settings (npm) ;
 * - code on Deno may do what its group, or the Sandbox Settings of the account, say (`permissions`) ;
 * - what a sandbox of a group may take of its server (`resources`) : its container is held to it, and code which needs more
 *   is told so, while the next call is answered.
 *
 * The first call of a group builds the image of its sandboxes. The rows on the machine of the server need Node.js and
 * Bun there. The bodies are in test/data/ts/Body11.ts.
 */
const data: ISheetFileFormat = {
    name: 'SEPARATE_SANDBOXES',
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
                    No: 5603,
                    Id: '1',
                    TestName: 'Keep the settings of the account : the sheet gives them back at its end',
                    Url: '/sites/users/$admin_id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    PreHook: `finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);`,
                    PostHook: `this.temp['sep_settings'] = JSON.parse(JSON.stringify(resp.data.settings || {}));`,
                },
                {
                    No: 6630,
                    Id: '1A',
                    TestName: 'Give the account the packages of the test account : a sheet before may have saved Sandbox Settings without them',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);
                        const settings = JSON.parse(JSON.stringify(this.temp['sep_settings']));
                        settings.sandbox = { ...(settings.sandbox || {}), environments: S.resolveJson5(ST.json.test_admin_user).settings.sandbox.environments };
                        body.settings = settings;
                    `,
                    Validate: `expect(resp.data.settings.sandbox.environments.javascript.packages.map((o) => o.name)).to.include('moment');`,
                },
                {
                    TestName: '2 to 12 : a group on Bun, shared by two custom APIs',
                },
                save(
                    5604,
                    '2',
                    'Save a custom API in a group on Bun : its version of Bun, a package, one sandbox, its Dockerfile',
                    `require('../data/ts/Body11').default.bunReports();`,
                    'sep_bun_reports',
                ),
                save(
                    5605,
                    '3',
                    'Save a second custom API of the group, which names the group and a package only, with a hook in its version',
                    `require('../data/ts/Body11').default.bunReportsMore();`,
                    'sep_bun_more',
                ),
                {
                    No: 5606,
                    Id: '4',
                    TestName: 'Call the first one : Bun, the file of the Dockerfile of the group, the packages of both APIs, and the meta names the group',
                    Url: '/custom-api/$admin_path/sep_bun_reports',
                    Headers: { 'x-am-meta': true, 'x-am-run-in-sandbox': 1 },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 480000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.bun.startsWith('1.'), resp.data.bun).eql(true);
                        expect(resp.data.marker).eql('sep_reports');
                        expect(resp.data.isOdd).eql('function');
                        expect(resp.data.leftPad).eql('function');
                        expect(resp.data.inSandbox).eql(true);
                        for (const by of resp.meta.runBy) {
                            expect(by.enableSeparateSandboxForThis).eql('sep_reports');
                            expect(by.runtime).eql('bun');
                            expect(by.allowAllPackagesOfAdmin).eql(false);
                            expect(by.runOnNativeProcess).eql(false);
                        }
                    `,
                    PostHook: `
                        this.temp['sep_pid'] = resp.data.pid;
                        this.temp['sep_port'] = resp.meta.runBy[0].port;
                    `,
                },
                {
                    No: 5607,
                    Id: '5',
                    TestName: 'Call the second one : the same sandbox, the same runner, and the hook of its version ran there too',
                    Url: '/custom-api/$admin_path/sep_bun_more',
                    Headers: { 'x-am-meta': true, 'x-am-run-in-sandbox': 1 },
                    StatusCode: 200,
                    Success: true,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.pid).eql(this.temp['sep_pid']);
                        expect(resp.data.hookPid).eql(this.temp['sep_pid']);
                        expect(resp.data.marker).eql('sep_reports');
                        for (const by of resp.meta.runBy) {
                            expect(by.port).eql(this.temp['sep_port']);
                            expect(by.enableSeparateSandboxForThis).eql('sep_reports');
                            expect(by.runtime).eql('bun');
                        }
                    `,
                },
                refused(
                    5608,
                    '6',
                    'An API of the group which names another version than the group : refused, in words',
                    'sep_bun_old',
                    `{ enableSeparateSandboxForThis: 'sep_reports', version: '1.2' }`,
                    `The custom API 'sep_bun_reports' of the group 'sep_reports' names the version '1' : ${SHARED}`,
                ),
                refused(
                    5609,
                    '7',
                    'An API of the group which names another version of a package of the group : refused, in words',
                    'sep_bun_odd',
                    `{ enableSeparateSandboxForThis: 'sep_reports', packages: { sandboxPackages: [{ name: 'is-odd', version: '3.0.0' }] } }`,
                    `The custom API 'sep_bun_reports' of the group 'sep_reports' names the package 'is-odd' in version '3.0.1' : ${SHARED}`,
                ),
                refused(
                    5611,
                    '9',
                    'A runtime without a group would change nothing : refused, with what to do',
                    'sep_no_group',
                    `{ runtime: 'bun' }`,
                    'separateSandboxSettings names its runtime but no group',
                    true,
                ),
                refused(
                    5612,
                    '10',
                    'A sandbox count which is none : refused',
                    'sep_count_zero',
                    `{ enableSeparateSandboxForThis: 'sep_x', sandboxCount: 0 }`,
                    'The sandbox count of a group is the most sandboxes of the group at a time : a whole number from 1 to 50.',
                ),
                refused(
                    5613,
                    '11',
                    'A restart sooner than a minute : refused, as the restart of the sandboxes of the account',
                    'sep_restart_soon',
                    `{ enableSeparateSandboxForThis: 'sep_x', autoRestart: { afterTheseMuchSeconds: 30 } }`,
                    "Minimum value of 'autoRestart.afterTheseMuchSeconds' can be 60 (0 : never).",
                ),
                refused(
                    5614,
                    '12',
                    'A Dockerfile which sets what starts the sandbox : refused',
                    'sep_cmd',
                    `{ enableSeparateSandboxForThis: 'sep_x', dockerFileOfSandbox: 'FROM {{AM_BASE_IMAGE}}\\nCMD ["node"]\\n{{AM_RUNNER}}' }`,
                    'dockerFileOfSandbox : CMD is set automatically',
                    true,
                ),
                {
                    TestName: '13 to 14 : the sandbox count of a group, and x-am-run-in-sandbox among its sandboxes',
                },
                save(
                    5615,
                    '13',
                    'Save a custom API in a group of two sandboxes',
                    `require('../data/ts/Body11').default.api('sep_busy', "{ enableSeparateSandboxForThis: 'sep_busy', sandboxCount: 2 }");`,
                    'sep_busy',
                ),
                {
                    No: 5616,
                    Id: '14',
                    TestName: 'Its calls meet its two sandboxes ; x-am-run-in-sandbox: 1 meets the oldest one, 2 the two oldest, 0 any',
                    Url: '/custom-api/$admin_path/sep_busy',
                    Headers: { 'x-am-meta': true },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 480000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        ${CALL}
                        const oldest = portsOf(resp)[0];
                        // While the first one takes calls the second one starts : the calls meet both.
                        const met = new Set([oldest]);
                        const until = Date.now() + 120000;
                        while (met.size < 2 && Date.now() < until) {
                            const said = await call({ 'x-am-meta': 'true' });
                            expect(said.success).eql(true);
                            portsOf(said).forEach((port) => met.add(port));
                            await pause(100);
                        }
                        expect(met.size, 'the second sandbox of the group takes calls').eql(2);
                        for (let i = 0; i < 10; i++) {
                            const said = await call({ 'x-am-meta': 'true' });
                            portsOf(said).forEach((port) => expect(met.has(port), 'never more than two').eql(true));
                        }
                        for (let i = 0; i < 10; i++) {
                            const said = await call({ 'x-am-meta': 'true', 'x-am-run-in-sandbox': '1' });
                            expect(portsOf(said)).eql([oldest, oldest]);
                            expect(said.meta.runBy.map((by) => by.publishToRedis)).eql([false, true]);
                        }
                        const both = new Set();
                        for (let i = 0; i < 12; i++) {
                            portsOf(await call({ 'x-am-meta': 'true', 'x-am-run-in-sandbox': '2' })).forEach((port) => both.add(port));
                        }
                        expect([...both].sort()).eql([...met].sort());
                        const any = await call({ 'x-am-meta': 'true', 'x-am-run-in-sandbox': '0' });
                        expect(any.meta.runBy.length).eql(1);
                    `,
                },
                {
                    TestName: '15 to 16 : the restart of a group, without a call failing',
                },
                save(
                    5617,
                    '15',
                    'Save a custom API in a group of one sandbox restarted every minute',
                    `require('../data/ts/Body11').default.api('sep_renewed', "{ enableSeparateSandboxForThis: 'sep_renewed', sandboxCount: 1, autoRestart: { afterTheseMuchSeconds: 60 } }");`,
                    'sep_renewed',
                ),
                {
                    No: 5618,
                    Id: '16',
                    TestName: 'Once its minute is over its sandbox gives its place to a new one : no call fails meanwhile',
                    Url: '/custom-api/$admin_path/sep_renewed',
                    Headers: { 'x-am-meta': true, 'x-am-run-in-sandbox': 1 },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 480000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        ${CALL}
                        const first = portsOf(resp)[0];
                        await pause(61000);
                        let now = first;
                        const until = Date.now() + 120000;
                        while (now === first && Date.now() < until) {
                            const said = await call({ 'x-am-meta': 'true', 'x-am-run-in-sandbox': '1' });
                            expect(said.success, JSON.stringify(said)).eql(true);
                            now = portsOf(said)[0];
                            await pause(200);
                        }
                        expect(now).not.eql(first);
                        for (let i = 0; i < 3; i++) {
                            expect(portsOf(await call({ 'x-am-meta': 'true', 'x-am-run-in-sandbox': '1' }))[0]).eql(now);
                        }
                    `,
                },
                {
                    TestName: '17 to 22 : code on the machine of the server, with the runtime and the packages of its group, else of the Sandbox Settings',
                },
                save(
                    5619,
                    '17',
                    'Save a custom API on the machine of the server, in a group on Bun with a package of its own',
                    `require('../data/ts/Body11').default.api('sep_native_bun', "{ enableSeparateSandboxForThis: 'sep_native', runtime: 'bun', version: '1', sandboxCount: 2, packages: { sandboxPackages: [{ name: 'left-pad', version: '1.3.0' }] } }", 'runOnNativeProcess: true,');`,
                    'sep_native_bun',
                ),
                {
                    No: 5620,
                    Id: '18',
                    TestName: 'Call it : Bun of the machine, with the package of its group, in no sandbox',
                    Url: '/custom-api/$admin_path/sep_native_bun',
                    Headers: { 'x-am-meta': true, 'x-am-run-in-sandbox': 1 },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 120000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(typeof resp.data.bun).eql('string');
                        expect(resp.data.leftPad).eql('function');
                        expect(resp.data.moment).eql(null);
                        expect(resp.data.inSandbox).eql(false);
                        expect(resp.meta.runBy.length).eql(1);
                        expect(resp.meta.runBy[0].port).eql(null);
                        expect(resp.meta.runBy[0].runtime).eql('bun');
                        expect(resp.meta.runBy[0].runOnNativeProcess).eql(true);
                    `,
                },
                save(
                    5621,
                    '19',
                    'Save a custom API on the machine of the server, in no group',
                    `require('../data/ts/Body11').default.api('sep_native_node', '{}', 'runOnNativeProcess: true,');`,
                    'sep_native_node',
                ),
                {
                    No: 5622,
                    Id: '20',
                    TestName: 'Call it : the packages of npm of the Sandbox Settings of the account are there',
                    Url: '/custom-api/$admin_path/sep_native_node',
                    Headers: { 'x-am-meta': true },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 120000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.moment).eql('function');
                        expect(resp.data.inSandbox).eql(false);
                        expect(resp.meta.runBy[0].runOnNativeProcess).eql(true);
                    `,
                },
                {
                    TestName: '22A to 22E : a group on Deno, and what its code may do',
                },
                save(
                    6673,
                    '22A',
                    'Save a custom API in a group on Deno, whose code may reach no host and start no program',
                    `require('../data/ts/Body11').default.api('sep_deno', "{ enableSeparateSandboxForThis: 'sep_deno', runtime: 'deno', permissions: { net: false, run: false } }");`,
                    'sep_deno',
                ),
                {
                    No: 6674,
                    Id: '22B',
                    TestName: 'Call it : it runs on Deno, in the sandbox of its group',
                    Url: '/custom-api/$admin_path/sep_deno',
                    Headers: { 'x-am-meta': true },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 240000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.deno.startsWith('2.'), resp.data.deno).eql(true);
                        expect(resp.data.bun).eql(null);
                        expect(resp.data.inSandbox).eql(true);
                        expect([resp.data.reaches, resp.data.starts]).eql(['NotCapable', 'NotCapable']);
                        for (const by of resp.meta.runBy) {
                            expect(by.enableSeparateSandboxForThis).eql('sep_deno');
                            expect(by.runtime).eql('deno');
                        }
                    `,
                },
                refused(
                    6675,
                    '22C',
                    'Another custom API of the group which says otherwise what the code may do : refused, with the one which says it',
                    'sep_deno_other',
                    `{ enableSeparateSandboxForThis: 'sep_deno', runtime: 'deno', permissions: { net: true } }`,
                    `The custom API 'sep_deno' of the group 'sep_deno' names`,
                    true,
                ),
                refused(
                    6676,
                    '22D',
                    'Permissions of a group which runs Node.js : refused, only Deno asks',
                    'sep_node_permissions',
                    `{ enableSeparateSandboxForThis: 'sep_node_asks', permissions: { net: false } }`,
                    'Node.js has no permissions : its code may do everything inside its sandbox.',
                    true,
                ),
                refused(
                    6677,
                    '22E',
                    'Permissions without a group would change nothing : refused, with what to do',
                    'sep_no_group_permissions',
                    `{ permissions: { net: false } }`,
                    'separateSandboxSettings names its permissions but no group',
                    true,
                ),
                {
                    TestName: '22F to 22L : the code of the account on Deno, and what the Sandbox Settings allow it',
                },
                {
                    No: 6666,
                    Id: '22F',
                    TestName: 'Save a custom API on Deno which reaches out of its sandbox, in no group',
                    Url: '/sites/functions',
                    Body: `require('../data/ts/Body11').default.denoWhichReaches();`,
                    StatusCode: 200,
                    Success: true,
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    Validate: `expect(resp.data.codeRuntime).eql('deno');`,
                    PostHook: `this.temp['sep_ids'] = [...(this.temp['sep_ids'] || []), resp.data._id];`,
                },
                {
                    No: 6667,
                    Id: '22G',
                    TestName: 'Without a word of the account it may do everything in its sandbox, as on Node.js : the network, another program, the variables',
                    Url: '/custom-api/$admin_path/sep_deno_reaches',
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 240000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.version).eql('2');
                        expect(resp.data.server).eql(200);
                        // (Nothing answers there : it was let through.)
                        expect(resp.data.elsewhere).eql('TypeError');
                        expect(resp.data.program).eql('ran');
                        expect(resp.data.variable).eql('true');
                    `,
                },
                {
                    No: 6668,
                    Id: '22H',
                    TestName: 'The account says what its code on Deno may do : one host, no other program, no variable',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);
                        body.settings = require('../data/ts/Body11').default.withDeno(this.temp['sep_settings'], { net: ['host.docker.internal'], run: false, env: false });
                    `,
                    Validate: `
                        const deno = resp.data.settings.sandbox.environments.javascript.runtimes.deno;
                        expect(deno).eql({ version: '2.9.9', permissions: { net: ['host.docker.internal'], run: false, env: false } });
                    `,
                },
                {
                    No: 6669,
                    Id: '22I',
                    TestName: 'Deno holds its code to that ; what API Maker does for the code (g.sys) needs none of it',
                    Url: '/custom-api/$admin_path/sep_deno_reaches',
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 120000,
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    Validate: `
                        expect(resp.data.server).eql(200);
                        expect(resp.data.elsewhere).eql('NotCapable');
                        expect(resp.data.program).eql('NotCapable');
                        // (A variable it may not read is not there, as one which was never set.)
                        expect(resp.data.variable).eql('none');
                        expect(resp.data.rows).to.be.oneOf(['object', 'undefined']);
                    `,
                },
                {
                    No: 6670,
                    Id: '22J',
                    TestName: 'A permission Deno does not have is refused',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: {},
                    Success: false,
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);
                        body.settings = require('../data/ts/Body11').default.withDeno(this.temp['sep_settings'], { network: true });
                    `,
                    Validate: `expect(resp.errors[0].message.startsWith("'network' is no permission of Deno : net, read, write, env, run, ffi, sys, import"), resp.errors[0].message).eql(true);`,
                },
                {
                    No: 6671,
                    Id: '22K',
                    TestName: 'A host of the list is written without its https://',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: {},
                    Success: false,
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);
                        body.settings = require('../data/ts/Body11').default.withDeno(this.temp['sep_settings'], { net: ['https://api.stripe.com/v1'] });
                    `,
                    Validate: `expect(resp.errors[0].message).contains("'https://api.stripe.com/v1' is no host");`,
                },
                {
                    TestName: '22M to 22T : what a sandbox of a group may take of its server',
                },
                save(
                    6678,
                    '22M',
                    'Save a custom API in a group whose sandbox may take 512 MB, and each of its runners 384 MB',
                    `require('../data/ts/Body11').default.keeps('sep_memory', "{ enableSeparateSandboxForThis: 'sep_memory', resources: { memoryMb: 512, processors: 1.5, runners: 2, runnerMemoryMb: 384 } }");`,
                    'sep_memory',
                ),
                keeps(6679, '22N', 'Call it : its container is held to that, and its runner is told its part', 50),
                keeps(6680, '22O', 'Its code needs more than a runner may take : an error which says so, with the limit it met', 3000, true),
                keeps(6681, '22P', 'The next call is answered : only the runner of that code ended', 50),
                refused(
                    6682,
                    '22Q',
                    'Another custom API of the group which gives its sandboxes more : refused, with the one which says it',
                    'sep_memory_other',
                    `{ enableSeparateSandboxForThis: 'sep_memory', resources: { memoryMb: 1024 } }`,
                    `The custom API 'sep_memory' of the group 'sep_memory' names another memory of its sandboxes (512) :`,
                    true,
                ),
                refused(
                    6683,
                    '22R',
                    'Less memory than the runtime of the group runs in : refused, with what it needs',
                    'sep_little',
                    `{ enableSeparateSandboxForThis: 'sep_little', resources: { runnerMemoryMb: 64 } }`,
                    'A runner of Node.js needs 96 MB of memory at the least, not 64.',
                    true,
                ),
                refused(
                    6684,
                    '22S',
                    'Resources which are none : refused, with the ones there are',
                    'sep_cpu',
                    `{ enableSeparateSandboxForThis: 'sep_cpu', resources: { cpu: 2 } }`,
                    `'cpu' is no resource of a sandbox : memoryMb, processors, runners, runnerMemoryMb, sharedMemoryMb.`,
                    true,
                ),
                refused(
                    6685,
                    '22T',
                    'Resources without a group would change nothing : refused, with what to do',
                    'sep_no_group_resources',
                    `{ resources: { memoryMb: 512 } }`,
                    'separateSandboxSettings names its resources but no group',
                    true,
                ),
                {
                    No: 5639,
                    Id: '24',
                    TestName: 'Give the account its settings back, and remove the custom APIs of the sheet',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id);
                        body.settings = this.temp['sep_settings'];
                    `,
                    Validate: `
                        for (const id of this.temp['sep_ids'] || []) {
                            const removed = await ST.ML.m.TestUtils.commonSitesApiServiceCall('DELETE', finalUrl.split('/sites/')[0] + '/sites/functions/' + id, undefined, undefined, undefined, undefined, undefined, undefined, false, false);
                            expect(removed._id).eql(id);
                        }
                    `,
                    PostHook: `
                        delete this.temp['sep_ids'];
                        delete this.temp['sep_settings'];
                        delete this.temp['sep_pid'];
                        delete this.temp['sep_port'];
                    `,
                },
            ],
        },
    ],
};

export default data;
