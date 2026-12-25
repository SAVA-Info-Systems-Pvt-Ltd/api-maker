import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

/**
 * The pages of the admin panel which read : the analytics of the APIs, the log explorer, the dashboards, the trees
 * and the lists of the code of an account, what the editors start from, the pages of the sandboxes and of the
 * schedulers, and the engine webhooks of the page Upgrade/Downgrade Engine. They answer for the person who asks, so the
 * sheet signs in as the administrator of the tests first (`AuthorizationOfRow`) ; nothing here changes what another sheet
 * reads.
 */
const data: ISheetFileFormat = {
    name: 'ADMIN_PAGES',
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
                    No: 3960,
                    Id: '1',
                    TestName: 'Sign in as the administrator of the tests : the pages which follow answer for who asks',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: S.resolveJson5(ST.json.test_admin_user).email, password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(S.resolveJson5(ST.json.test_admin_user).password, S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: ST.accessToken })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.accessToken).to.be.a('string'); expect(resp.data.refreshToken).to.be.a('string'); expect(resp.data._id).eql(ST.g.adminUser._id.toString()); expect(resp.data.userType).eql('ADMIN');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin_jwt'] = resp.data.accessToken; this.temp['admin_refresh'] = resp.data.refreshToken;`,
                    // @formatter:on
                },
                {
                    No: 3977,
                    Id: '18',
                    TestName: 'Log Explorer : the last logs of the account',
                    Url: '/sites/logs/explorer/query',
                    Body: { filter: {}, limit: 5 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); this.temp['log_id'] = resp.data.rows && resp.data.rows.items && resp.data.rows.items[0] && resp.data.rows.items[0]._id;`,
                    // @formatter:on
                },
                {
                    No: 3978,
                    Id: '19',
                    TestName: 'Log Explorer : a search with a text, a field, the histogram and the facets, oldest first',
                    Url: '/sites/logs/explorer/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ filter: { text: 'custom', from: new Date(Date.now() - 24 * 3600 * 1000).toISOString(), to: new Date().toISOString(), fields: [{ field: 'statusCode', values: [200] }, { field: 'reqMethod', values: ['DELETE'], negate: true }] }, include: { rows: true, histogram: true, facets: true }, facetFields: ['statusCode', 'apiCategory'], buckets: 12, limit: 3, sort: 'oldest' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 3979,
                    Id: '20',
                    TestName: 'Log Explorer : what is no id of a log is said',
                    Url: '/sites/logs/explorer/detail/not-an-id',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("is not a valid log id.");`,
                    // @formatter:on
                },
                {
                    No: 3980,
                    Id: '21',
                    TestName: 'Log Explorer : a log which is gone is said',
                    Url: '/sites/logs/explorer/detail/0123456789abcdef01234567',
                    Method: 'get',
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('This log no longer exists.');`,
                    // @formatter:on
                },
                {
                    No: 3981,
                    Id: '22',
                    TestName: 'Log Explorer : the export of what a search finds',
                    Url: '/sites/logs/explorer/export',
                    Body: { filter: {}, limit: 2 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 3982,
                    Id: '23',
                    TestName: 'The dashboard of an administrator',
                    Url: '/sites/admin-dashboards/get-admin-dashboard/$admin_id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 3983,
                    Id: '24',
                    TestName: 'The summary dashboard : redis, the databases, the servers',
                    Url: '/sites/instances/summary-dashboard',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.redisOverview).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 3984,
                    Id: '25',
                    TestName: 'What is set up outside API Maker : redis and the logs',
                    Url: '/sites/instances/get-external-setup-status',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.isRedisSetupDone).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 3985,
                    Id: '26',
                    TestName: 'What the panel needs to know of the backend (how the server was installed too)',
                    Url: '/sites/instances/settings/backend-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.edition).eql('rust');
                        expect(['launchpad', 'script', 'docker', 'npm', 'manual', 'source']).to.include(resp.data.installedBy);`,
                    // @formatter:on
                },
                {
                    No: 6629,
                    Id: '26x',
                    TestName: 'The version of the server and the latest one of npm (no latest one without internet)',
                    Url: '/sites/instances/settings/engine-version',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.current).to.be.a('string'); expect(resp.data.newer).to.be.a('boolean'); if (resp.data.latest !== undefined) expect(resp.data.latest).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 3986,
                    Id: '27',
                    TestName: 'The values the API Testing page starts from',
                    Url: '/sites/instances/get-default-api-values-for-ui',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.headers).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 3988,
                    Id: '29',
                    TestName: 'The recent hits of the deployment hooks',
                    Url: '/sites/deployment-hooks/$admin_path/get-list-of-recent-hits-from-ips',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 3989,
                    Id: '30',
                    TestName: 'The servers which are connected',
                    Url: '/sites/instances/$admin_path/get-all-connected-servers',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.at.least(1); expect(resp.data[0]._id).to.be.a('string'); expect(resp.data[0].name).contains(resp.data[0]._id);`,
                    // @formatter:on
                },
                {
                    No: 3990,
                    Id: '31',
                    TestName: 'The counters of the auto increment fields',
                    Url: '/sites/instances/$admin_path/get-all-auto-increment',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array'); for (const counter of resp.data) expect(counter.key).eql([counter.instance, counter.database, counter.collection, counter.field].join(':'));`,
                    // @formatter:on
                },
                {
                    No: 3991,
                    Id: '32',
                    TestName: 'The keys kept in redis for the account, as a tree',
                    Url: '/sites/instances/get-redis-keys-tree',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 3993,
                    Id: '34',
                    TestName: 'A cron expression which is one',
                    Url: '/sites/schedulers/cron/is-expression-valid',
                    Method: 'get',
                    QueryParams: { expr: '*/5 * * * *' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.valid).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 3994,
                    Id: '35',
                    TestName: 'A cron expression which is none',
                    Url: '/sites/schedulers/cron/is-expression-valid',
                    Method: 'get',
                    QueryParams: { expr: 'every now and then' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.valid).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 3995,
                    Id: '36',
                    TestName: 'The next runs of the intervals of a scheduler, and what is said of the ones which have none',
                    Url: '/sites/schedulers/run-info',
                    Body: { intervals: [{ timeInterval: '*/5 * * * *', timeZone: 'Asia/Kolkata', active: true }, { timeInterval: 'CUSTOM', customInterval: ' 0 9 * * 1 ', timeZone: 'UTC', active: false }, { timeInterval: 'never', timeZone: 'UTC' }, { timeInterval: '* * * * *' }, { timeZone: 'UTC' }, { timeInterval: '* * * * *', timeZone: 'Mars/Olympus' }], count: 3 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const rows = resp.data.intervals; expect(resp.data.serverTime).to.be.a('number'); expect(rows.length).eql(6); expect(rows[0].valid).eql(true); expect(rows[0].nextRuns.length).eql(3); expect(rows[0].nextRuns[0]).to.be.above(resp.data.serverTime); expect(rows[1].cron).eql('0 9 * * 1'); expect(rows[1].valid).eql(true); expect(rows[1].active).eql(false); expect(rows[2].valid).eql(false); expect(rows[2].error).to.be.a('string'); expect(rows[3].error).eql('Please select a time zone.'); expect(rows[4].error).eql('Please provide a cron expression.'); expect(rows[5].error).eql('Invalid timezone.');`,
                    // @formatter:on
                },
                {
                    No: 3996,
                    Id: '37',
                    TestName: 'The next runs : thirty at most, five when the count is none',
                    Url: '/sites/schedulers/run-info',
                    Body: { intervals: [{ timeInterval: '* * * * *', timeZone: 'UTC' }], count: 500 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.intervals[0].nextRuns.length).eql(30);`,
                    // @formatter:on
                },
                {
                    No: 3997,
                    Id: '38',
                    TestName: 'The next runs : what is no id of a scheduler is said',
                    Url: '/sites/schedulers/run-info',
                    Body: { intervals: [], schedulerId: 'not-an-id' },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("is not a valid scheduler id.");`,
                    // @formatter:on
                },
                {
                    No: 3998,
                    Id: '39',
                    TestName: 'The next runs : a scheduler which is gone is said',
                    Url: '/sites/schedulers/run-info',
                    Body: { intervals: [], schedulerId: '0123456789abcdef01234567' },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This scheduler no longer exists.');`,
                    // @formatter:on
                },
                {
                    No: 3999,
                    Id: '40',
                    TestName: 'Which server runs each scheduler',
                    Url: '/sites/schedulers/running-on',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4000,
                    Id: '41',
                    TestName: 'The languages and the runtimes code runs on',
                    Url: '/sites/sandbox/catalog',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.families.map(family => family.family)).eql(['javascript']); for (const runtime of resp.data.families.flatMap(family => family.runtimes)) expect(runtime.needs.memoryMb, runtime.name).to.be.within(128, 1024);`,
                    // @formatter:on
                },
                {
                    No: 4001,
                    Id: '42',
                    TestName: 'The sandboxes of the account : the environments, what is built on which server',
                    Url: '/sites/sandbox/overview',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.sandboxCount).to.be.a('number'); expect(resp.data.servers[resp.data.server].name).to.be.a('string'); expect(resp.data.environments.some(environment => environment.family === 'javascript' && environment.isDefault === true)).eql(true); for (const environment of resp.data.environments) expect(environment.builds, environment.key).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4002,
                    Id: '43',
                    TestName: 'The versions a runtime can be asked in',
                    Url: '/sites/sandbox/runtime-versions',
                    Method: 'get',
                    QueryParams: { runtime: 'bun' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 4003,
                    Id: '44',
                    TestName: 'A registry which is none is said',
                    Url: '/sites/sandbox/packages/search',
                    Method: 'get',
                    QueryParams: { registry: 'hex', text: 'junit' },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("is no registry of packages");`,
                    // @formatter:on
                },
                {
                    No: 4004,
                    Id: '45',
                    TestName: 'What a sandbox is built from by default : get-default-dockerfile',
                    Url: '/sites/types/get-default-dockerfile',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4005,
                    Id: '46',
                    TestName: 'What a sandbox is built from by default : get-default-dockerfile-base',
                    Url: '/sites/types/get-default-dockerfile-base',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4006,
                    Id: '47',
                    TestName: 'What a sandbox is built from by default : get-default-dockerfile-extended-base',
                    Url: '/sites/types/get-default-dockerfile-extended-base',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4007,
                    Id: '48',
                    TestName: 'What a sandbox is built from by default : get-default-pnpm-workspace-yaml',
                    Url: '/sites/types/get-default-pnpm-workspace-yaml',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4008,
                    Id: '49',
                    TestName: 'The declarations of the tables for the editors of TypeScript : a map of files, as it is',
                    Url: '/sites/types/$admin_id/db-interfaces',
                    Body: {},
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const files = Object.keys(resp).filter(name => name.startsWith('file:///')); expect(files.some(name => name.endsWith('db-interfaces.d.ts'))).eql(true); expect(resp[files[0]]).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4009,
                    Id: '50',
                    TestName: 'The languages a request can be written in as a snippet',
                    Url: '/sites/postman/language-list',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.some(item => item.key === 'curl')).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4010,
                    Id: '51',
                    TestName: 'A request written as a snippet of curl',
                    Url: '/sites/postman/get-snippet',
                    Body: { key: 'curl', label: 'cURL - cURL', syntax_mode: 'powershell', variant: 'cURL', url: 'http://localhost:48246/api/schema/test/mongodb/inventory/customers', method: 'GET', header: { 'x-am-authorization': 'token' }, queryParams: { page: '1' } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('curl'); expect(resp.data).contains('x-am-authorization: token'); expect(resp.data).contains('page=1');`,
                    // @formatter:on
                },
                {
                    No: 4011,
                    Id: '52',
                    TestName: 'A request with a body written as a snippet of Python',
                    Url: '/sites/postman/get-snippet',
                    Body: { key: 'python', variant: 'Requests', url: 'http://localhost:48246/api/schema/test/mongodb/inventory/customers', method: 'POST', header: { 'Content-Type': 'application/json' }, body: JSON.stringify({ first_name: 'Ada' }), bodyMode: 'raw' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('import requests'); expect(resp.data).contains('first_name');`,
                    // @formatter:on
                },
                {
                    No: 4012,
                    Id: '53',
                    TestName: 'A snippet without a language is empty',
                    Url: '/sites/postman/get-snippet',
                    Body: { url: 'http://localhost:48246/', method: 'GET' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('');`,
                    // @formatter:on
                },
                {
                    No: 4013,
                    Id: '54',
                    TestName: 'The model a JSON has in TypeScript',
                    Url: '/sites/mock/get-model-from-json',
                    Body: { language: 'TypeScript', className: 'Person', json: { name: 'Ada', age: 36, tags: ['a'], address: { city: 'London' } } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array'); expect(resp.data.join(' ')).contains('export interface Person'); expect(resp.data.join(' ')).contains('export interface Address');`,
                    // @formatter:on
                },
                {
                    No: 4014,
                    Id: '55',
                    TestName: 'The model a JSON has in Go',
                    Url: '/sites/mock/get-model-from-json',
                    Body: { language: 'Go', className: 'Person', json: { name: 'Ada', age: 36 } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.join(' ')).contains('type Person struct');`,
                    // @formatter:on
                },
                {
                    No: 4015,
                    Id: '56',
                    TestName: 'The custom APIs of the account as a tree',
                    Url: '/sites/functions/$admin_path/get-custom-apis-tree',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4016,
                    Id: '57',
                    TestName: 'The utility classes as a tree',
                    Url: '/sites/functions/$admin_path/get-utility-class-kendo-tree',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4017,
                    Id: '58',
                    TestName: 'The events as a tree',
                    Url: '/sites/functions/$admin_path/get-event-kendo-tree',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4018,
                    Id: '59',
                    TestName: 'The WebSocket events as a tree',
                    Url: '/sites/functions/$admin_path/get-ws-event-kendo-tree',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4019,
                    Id: '60',
                    TestName: 'The WebSocket events as a grid',
                    Url: '/sites/web-socket-events/$admin_path/get-ws-event-kendo-grid',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 4020,
                    Id: '61',
                    TestName: 'The schemas of the account as a tree',
                    Url: '/sites/instances/$admin_path/get-all-schemas-tree',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4021,
                    Id: '62',
                    TestName: 'What the API Testing page lists : the system APIs',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4022,
                    Id: '63',
                    TestName: 'What the API Testing page lists : the custom APIs',
                    Url: '/sites/functions/$admin_path/custom-api-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4023,
                    Id: '64',
                    TestName: 'What the API Testing page lists : the token generators',
                    Url: '/sites/token-generators/$admin_path/token-generators-api-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4024,
                    Id: '65',
                    TestName: 'What the API Testing page lists : the schedulers',
                    Url: '/sites/schedulers/$admin_path/schedulers-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4025,
                    Id: '66',
                    TestName: 'What the API Testing page lists : the migration scripts',
                    Url: '/sites/databases-migration/$admin_path/db-migration-scripts-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4026,
                    Id: '67',
                    TestName: 'What the API Testing page lists : the process initializers',
                    Url: '/sites/process-initializers/$admin_path/process-initializers-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4027,
                    Id: '68',
                    TestName: 'What the API Testing page lists : the hooks of instances',
                    Url: '/sites/instance-hooks/$admin_path/instance-hooks-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4028,
                    Id: '69',
                    TestName: 'What the API Testing page lists : the hooks of databases',
                    Url: '/sites/database-hooks/$admin_path/database-hooks-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4029,
                    Id: '70',
                    TestName: 'What the API Testing page lists : the hooks of tables',
                    Url: '/sites/collection-hooks/$admin_path/collection-hooks-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4030,
                    Id: '71',
                    TestName: 'What the API Testing page lists : the APIs of a table',
                    Url: '/sites/instances/$admin_path/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `([{ instanceName: ST.g.instances.mongodb.name, instance: ST.g.instances.mongodb._id, db: 'inventory', database: 'inventory', collection: 'customers', name: 'customers' }])`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array'); expect(resp.data.length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4031,
                    Id: '72',
                    TestName: 'The databases of an instance',
                    Url: '/sites/instances/$admin_path/get-databases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceIds: [ST.g.instances.mongodb._id] })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.data)).contains('inventory');`,
                    // @formatter:on
                },
                {
                    No: 4032,
                    Id: '73',
                    TestName: 'The tables of a database',
                    Url: '/sites/instances/$admin_path/get-collections',
                    // @formatter:off
                    // language=JavaScript
                    Body: `([{ instanceName: ST.g.instances.mongodb.name, database: 'inventory' }])`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.data)).contains('customers');`,
                    // @formatter:on
                },
                {
                    No: 4033,
                    Id: '74',
                    TestName: 'How many rows a table has',
                    Url: '/sites/instances/$admin_path/get-table-count',
                    // @formatter:off
                    // language=JavaScript
                    Body: `([{ instanceName: ST.g.instances.mongodb.name, database: 'inventory', collection: 'customers' }])`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 4034,
                    Id: '75',
                    TestName: 'The indexes of a table',
                    Url: '/sites/instances/$admin_path/get-indexes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `([{ instanceName: ST.g.instances.mongodb.name, database: 'inventory', collection: 'customers' }])`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 4036,
                    Id: '77',
                    TestName: 'A payload needs the administrator it is made for : a person names its own account',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ categoryId: 'SYSTEM_APIS', api: { id: 'GET_SECRET' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("This page belongs to another account");`,
                    // @formatter:on
                },
                {
                    No: 4037,
                    Id: '78',
                    TestName: 'A payload of a kind of API which has none is refused',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SCHEDULERS', api: { id: 'x' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to generate mock data');`,
                    // @formatter:on
                },
                {
                    No: 4038,
                    Id: '79',
                    TestName: 'The rows a table is given by a bulk insert : as many as asked, made of its columns',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_BULK_INSERT' }, type: 'ARRAY', rowsCount: 3 })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(3); expect(Object.keys(resp.data[0]).length).to.be.at.least(3); this.temp['payload_keys'] = Object.keys(resp.data[0]);`,
                    // @formatter:on
                },
                {
                    No: 4039,
                    Id: '80',
                    TestName: 'One row of a table',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_BULK_INSERT' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data)).eql(this.temp['payload_keys']);`,
                    // @formatter:on
                },
                {
                    No: 4040,
                    Id: '81',
                    TestName: 'Two rows of a table when no number is asked',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_MASTER_SAVE' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 4041,
                    Id: '82',
                    TestName: 'The body of a query of a table : find, select, sort, deep, of its first columns',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_QUERY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data.find)).eql(this.temp['payload_keys']); expect(resp.data.limit).eql(10); expect(resp.data.skip).eql(2); expect(resp.data.select).eql(this.temp['payload_keys'][0] + ', ' + this.temp['payload_keys'][1]); expect(resp.data.sort).eql(this.temp['payload_keys'][0]); expect(resp.data.deep.length).eql(1); expect(resp.data.getTotalCount).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 4042,
                    Id: '83',
                    TestName: 'The body of an update of many rows',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_UPDATE_MANY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data)).eql(['find', 'updateData']); expect(Object.keys(resp.data.updateData)).eql(this.temp['payload_keys']);`,
                    // @formatter:on
                },
                {
                    No: 4043,
                    Id: '84',
                    TestName: 'The body of an update by id',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_PUT_UPDATE_BY_ID', requestMethod: 'PUT' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data)).eql(this.temp['payload_keys']);`,
                    // @formatter:on
                },
                {
                    No: 4044,
                    Id: '85',
                    TestName: 'The body of the operations on a list of a row',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_ARRAY_OPERATIONS' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.operations[0].operation).eql('push'); expect(resp.data.operations[0].dataToPush).eql(['YELLOW', 'SKY_BLUE']);`,
                    // @formatter:on
                },
                {
                    No: 4045,
                    Id: '86',
                    TestName: 'The body of a delete by a query',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_QUERY_DELETE' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.limit).eql(1); expect(resp.data.deep[0].t_col).eql('target_column');`,
                    // @formatter:on
                },
                {
                    No: 4046,
                    Id: '87',
                    TestName: 'The stages of an aggregation',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_AGGREGATE' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2); expect(Object.keys(resp.data[0])).eql(['$match']); expect(resp.data[1].$sort[this.temp['payload_keys'][0]]).eql(-1);`,
                    // @formatter:on
                },
                {
                    No: 4047,
                    Id: '88',
                    TestName: 'The body of a count',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', requestMethod: 'POST', isHavingBody: true, id: 'SCHEMA_POST_COUNT' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data)).eql(['find']);`,
                    // @formatter:on
                },
                {
                    No: 4048,
                    Id: '89',
                    TestName: 'The body of a query of a table without a schema names sample keys',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'GEN', requestMethod: 'POST', isHavingBody: true, id: 'GEN_POST_QUERY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.find).eql({}); expect(resp.data.select).eql('sample_key1, sample_key2'); expect(resp.data.sort).eql('sample_key1');`,
                    // @formatter:on
                },
                {
                    No: 4049,
                    Id: '90',
                    TestName: 'A bulk insert into a table without a schema starts empty : a row',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'GEN', requestMethod: 'POST', isHavingBody: true, id: 'GEN_POST_BULK_INSERT' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 4050,
                    Id: '91',
                    TestName: 'A bulk insert into a table without a schema starts empty : rows',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'GEN', requestMethod: 'POST', isHavingBody: true, id: 'GEN_MASTER_SAVE' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 4051,
                    Id: '92',
                    TestName: 'An API of a table which reads has no body',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'INSTANCES', api: { category: 'SCHEMA', requestMethod: 'GET', isHavingBody: false, id: 'SCHEMA_GET_ALL' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to generate mock data');`,
                    // @formatter:on
                },
                {
                    No: 4052,
                    Id: '93',
                    TestName: 'The rows of the body a custom API asks for',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'CUSTOM_APIS', api: { reqBodySchema: { name: 'string', age: { __type: 'number', validations: { min: 18, max: 20 } }, mail: { __type: 'string', validations: { email: true } }, kind: { __type: 'string', validations: { enum: ['A', 'B'] } }, tags: [{ __type: 'string' }], address: { city: 'string' } } }, type: 'ARRAY', rowsCount: 4 })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(4); for (const made of resp.data) { expect(made.name).to.be.a('string'); expect(made.age).to.be.within(18, 20); expect(made.mail).contains('@'); expect(['A', 'B']).contains(made.kind); expect(made.tags).to.be.an('array'); expect(made.address.city).to.be.a('string'); }`,
                    // @formatter:on
                },
                {
                    No: 4053,
                    Id: '94',
                    TestName: 'A custom API which asks for no body gets an empty one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'CUSTOM_APIS', api: { name: 'no-body' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 4054,
                    Id: '95',
                    TestName: 'The body of a token generator, named without its label',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'TOKEN_GENERATORS', api: { name: 'orders_token (Orders)' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ name: 'orders_token', u: 'user_name', p: 'password' });`,
                    // @formatter:on
                },
                {
                    No: 4055,
                    Id: '96',
                    TestName: 'The bodies of a token generator named by its own name',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'TOKEN_GENERATORS', api: { tokenGeneratorName: 'by_name', name: 'another (Label)' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2); expect(resp.data[1].name).eql('by_name');`,
                    // @formatter:on
                },
                {
                    No: 4056,
                    Id: '97',
                    TestName: 'A token generator without a name gets a name to fill',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'TOKEN_GENERATORS', api: { id: 'x' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('token_generator_name');`,
                    // @formatter:on
                },
                {
                    No: 4057,
                    Id: '98',
                    TestName: 'The body of the system API GET_TABLE_META : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_TABLE_META' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4058,
                    Id: '99',
                    TestName: 'The body of the system API GET_TABLE_META : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_TABLE_META' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4059,
                    Id: '100',
                    TestName: 'The body of the system API GET_INDEXES : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_INDEXES' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4060,
                    Id: '101',
                    TestName: 'The body of the system API GET_INDEXES : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_INDEXES' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4061,
                    Id: '102',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_DB : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_DB' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4062,
                    Id: '103',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_DB : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_DB' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4063,
                    Id: '104',
                    TestName: 'The body of the system API CREATE_INDEXES : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'CREATE_INDEXES' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4064,
                    Id: '105',
                    TestName: 'The body of the system API CREATE_INDEXES : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'CREATE_INDEXES' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4065,
                    Id: '106',
                    TestName: 'The body of the system API DROP_INDEXES : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'DROP_INDEXES' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4066,
                    Id: '107',
                    TestName: 'The body of the system API DROP_INDEXES : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'DROP_INDEXES' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4067,
                    Id: '108',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_CUSTOM_APIS : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_CUSTOM_APIS' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4068,
                    Id: '109',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_CUSTOM_APIS : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_CUSTOM_APIS' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4069,
                    Id: '110',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_SYSTEM_APIS : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_SYSTEM_APIS' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4070,
                    Id: '111',
                    TestName: 'The body of the system API RESET_REDIS_CACHE_SYSTEM_APIS : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'RESET_REDIS_CACHE_SYSTEM_APIS' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4071,
                    Id: '112',
                    TestName: 'The system API SET_REDIS_KEY has no example of one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'SET_REDIS_KEY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4072,
                    Id: '113',
                    TestName: 'The body of the system API SET_REDIS_KEY : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'SET_REDIS_KEY' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4073,
                    Id: '114',
                    TestName: 'The body of the system API GET_REDIS_KEY : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_REDIS_KEY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4074,
                    Id: '115',
                    TestName: 'The body of the system API GET_REDIS_KEY : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_REDIS_KEY' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4075,
                    Id: '116',
                    TestName: 'The system API REMOVE_REDIS_KEY has no example of one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'REMOVE_REDIS_KEY' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4076,
                    Id: '117',
                    TestName: 'The body of the system API REMOVE_REDIS_KEY : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'REMOVE_REDIS_KEY' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4077,
                    Id: '118',
                    TestName: 'The body of the system API GET_SECRET : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_SECRET' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4078,
                    Id: '119',
                    TestName: 'The body of the system API GET_SECRET : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_SECRET' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4079,
                    Id: '120',
                    TestName: 'The body of the system API CALL_EXTERNAL_API : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'CALL_EXTERNAL_API' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4080,
                    Id: '121',
                    TestName: 'The body of the system API CALL_EXTERNAL_API : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'CALL_EXTERNAL_API' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4081,
                    Id: '122',
                    TestName: 'The body of the system API GET_TOKEN : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_TOKEN' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4082,
                    Id: '123',
                    TestName: 'The body of the system API GET_TOKEN : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_TOKEN' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4083,
                    Id: '124',
                    TestName: 'The body of the system API HASH_DATA : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'HASH_DATA' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4084,
                    Id: '125',
                    TestName: 'The system API HASH_DATA has no example of many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'HASH_DATA' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4085,
                    Id: '126',
                    TestName: 'The body of the system API ENCRYPT_DATA : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'ENCRYPT_DATA' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4086,
                    Id: '127',
                    TestName: 'The system API ENCRYPT_DATA has no example of many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'ENCRYPT_DATA' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4087,
                    Id: '128',
                    TestName: 'The body of the system API DECRYPT_DATA : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'DECRYPT_DATA' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4088,
                    Id: '129',
                    TestName: 'The system API DECRYPT_DATA has no example of many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'DECRYPT_DATA' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4089,
                    Id: '130',
                    TestName: 'The body of the system API EMIT_EVENT : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'EMIT_EVENT' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4090,
                    Id: '131',
                    TestName: 'The body of the system API EMIT_EVENT : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'EMIT_EVENT' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4091,
                    Id: '132',
                    TestName: 'The body of the system API EMIT_EVENT_WS : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'EMIT_EVENT_WS' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4092,
                    Id: '133',
                    TestName: 'The body of the system API EMIT_EVENT_WS : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'EMIT_EVENT_WS' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4093,
                    Id: '134',
                    TestName: 'The body of the system API IS_VALID_DATA_FOR_TABLE : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_DATA_FOR_TABLE' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4094,
                    Id: '135',
                    TestName: 'The body of the system API IS_VALID_DATA_FOR_TABLE : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_DATA_FOR_TABLE' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4095,
                    Id: '136',
                    TestName: 'The body of the system API IS_VALID_DATA_FOR_CUSTOM_API : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_DATA_FOR_CUSTOM_API' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4096,
                    Id: '137',
                    TestName: 'The body of the system API IS_VALID_DATA_FOR_CUSTOM_API : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_DATA_FOR_CUSTOM_API' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4099,
                    Id: '140',
                    TestName: 'The body of the system API IS_VALID_CONNECTION_STRING : one',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_CONNECTION_STRING' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object'); expect(Object.keys(resp.data).length).to.be.at.least(1);`,
                    // @formatter:on
                },
                {
                    No: 4100,
                    Id: '141',
                    TestName: 'The body of the system API IS_VALID_CONNECTION_STRING : many',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'IS_VALID_CONNECTION_STRING' }, type: 'ARRAY' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.eql(null); expect(JSON.stringify(resp.data).length).to.be.above(2);`,
                    // @formatter:on
                },
                {
                    No: 4101,
                    Id: '142',
                    TestName: 'A system API without a body has no example',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_BACKEND_VERSION' }, type: 'SINGLE' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4102,
                    Id: '143',
                    TestName: 'An example of no kind is nothing',
                    Url: '/sites/instances/generate-payload-for-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString(), categoryId: 'SYSTEM_APIS', api: { id: 'GET_SECRET' } })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4103,
                    Id: '144',
                    TestName: 'Who is signed in, encrypted for the way to the browser',
                    Url: '/sites/users/get-user-info',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl += '?id=' + ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const person = JSON.parse(S.ML.m.EncryptionUtilsAM.getDecryptedStringAESRandom(resp.data, S.ML.m.GeneralUtils.getCommunicationSecretAM())); expect(person._id).eql(ST.g.adminUser._id.toString()); expect(person.apiPath).eql(ST.g.adminUser.apiPath); expect(person.email).eql(S.resolveJson5(ST.json.test_admin_user).email);`,
                    // @formatter:on
                },
                {
                    No: 4104,
                    Id: '145',
                    TestName: 'Who is signed in : nobody for an id of nobody',
                    Url: '/sites/users/get-user-info',
                    Method: 'get',
                    QueryParams: { id: '0123456789abcdef01234567' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(S.ML.m.EncryptionUtilsAM.getDecryptedStringAESRandom(resp.data, S.ML.m.GeneralUtils.getCommunicationSecretAM())).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 4105,
                    Id: '146',
                    TestName: 'The settings of an account, with the environments of its sandboxes',
                    Url: '/sites/users/settings/get-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl += '?adminId=' + ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.sandbox.environments).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 6686,
                    Id: '146A',
                    TestName: 'What a sandbox of every runtime may take of its server is saved with the account',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: { 'settings.sandbox.resources': { memoryMb: 4096, processors: 1.5 } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.settings.sandbox.resources).eql({ memoryMb: 4096, processors: 1.5 });`,
                    // @formatter:on
                },
                {
                    No: 6687,
                    Id: '146B',
                    TestName: 'The page reads it back',
                    Url: '/sites/users/settings/get-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl += '?adminId=' + ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.sandbox.resources).eql({ memoryMb: 4096, processors: 1.5 });`,
                    // @formatter:on
                },
                {
                    No: 6688,
                    Id: '146C',
                    TestName: 'The overview says what a sandbox of each runtime may take, and the runners it opens',
                    Url: '/sites/sandbox/overview',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const node = resp.data.environments.find(environment => environment.key === 'node'); expect([node.resources.memoryMb, node.resources.processors, node.resources.runners]).eql([4096, 1.5, null]); expect(node.mostRunners).to.be.within(1, 4); expect(node.outOfMemory).to.be.an('object'); expect(resp.data.groups).to.be.an('array'); expect(resp.data.servers[resp.data.server].memoryMb).to.be.greaterThan(0);`,
                    // @formatter:on
                },
                {
                    No: 6689,
                    Id: '146D',
                    TestName: 'What no sandbox can have is refused in words, and nothing changes',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: { 'settings.sandbox.resources': { memoryMb: 64 } },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('The memory of a sandbox (memoryMb) is a whole number of MB from 128 : 0 for no limit.');`,
                    // @formatter:on
                },
                {
                    No: 6690,
                    Id: '146E',
                    TestName: 'Back to no limit',
                    Url: '/sites/users/$admin_id',
                    Method: 'put',
                    Body: { 'settings.sandbox.resources': null },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.settings.sandbox.resources || null).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4106,
                    Id: '147',
                    TestName: 'The settings of an account which is not there',
                    Url: '/sites/users/settings/get-settings',
                    Method: 'get',
                    QueryParams: { adminId: '0123456789abcdef01234567' },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("reading 'settings'");`,
                    // @formatter:on
                },
                {
                    No: 4107,
                    Id: '148',
                    TestName: 'A captcha to sign in with : a picture and its key',
                    Url: '/sites/users/captcha',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    // A debug build asks for no captcha unless AM_CAPTCHA is true : it answers { off: true }, the page hides it.
                    Validate: `this.temp['captcha_off'] = resp.data.off === true; if (this.temp['captcha_off']) { expect(resp.data).eql({ off: true }); return; } expect(resp.data.data).contains('<svg'); expect(resp.data.key).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4108,
                    Id: '149',
                    TestName: 'The second factors of who is signed in',
                    Url: '/sites/users/mfa/status',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.email).eql(S.resolveJson5(ST.json.test_admin_user).email); expect(resp.data.totpEnabled).eql(false); expect(resp.data.recoveryCodesRemaining).eql(0); for (const key of ['totpEnforced', 'recoveryCodesEnabled']) expect(resp.data[key], key).to.be.a('boolean');`,
                    // @formatter:on
                },
                {
                    No: 4109,
                    Id: '150',
                    TestName: 'New tokens for a refresh token',
                    Url: '/sites/users/refresh-token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ refreshToken: this.temp['admin_refresh'] })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.accessToken.split('.').length).eql(3); expect(resp.data.refreshToken.split('.').length).eql(3); expect(resp.data.accessToken).not.eql(resp.data.refreshToken);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin_jwt_renewed'] = resp.data.accessToken;`,
                    // @formatter:on
                },
                {
                    No: 4110,
                    Id: '151',
                    TestName: 'The renewed token is the one of who signed in',
                    Url: '/sites/users/mfa/status',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt_renewed'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.email).eql(S.resolveJson5(ST.json.test_admin_user).email);`,
                    // @formatter:on
                },
                {
                    No: 4111,
                    Id: '152',
                    TestName: 'An access token renews nothing',
                    Url: '/sites/users/refresh-token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ refreshToken: this.temp['admin_jwt'] })`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Access tokens are not permitted for token renewal.');`,
                    // @formatter:on
                },
                 {
                    No: 4112,
                    Id: '153',
                    TestName: 'A wrong password signs nobody in, and says nothing of who is there',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: S.resolveJson5(ST.json.test_admin_user).email, password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('not the password', S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: ST.accessToken })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                 {
                    No: 4113,
                    Id: '154',
                    TestName: 'A person who is not there is answered the same',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: 'nobody@nowhere.test', password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('whatever', S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: ST.accessToken })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                 {
                    No: 4114,
                    Id: '155',
                    TestName: 'A sign in with a captcha which is none is refused',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: S.resolveJson5(ST.json.test_admin_user).email, password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('whatever', S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: 'not the captcha', captchaKey: 'no-such-key' })`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `if (this.temp['captcha_off']) { test.StatusCode = 200; test.Success = true; test.Validate = 'expect(resp.data).eql(null);'; }`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).to.match(/captcha/i);`,
                    // @formatter:on
                },
                 {
                    No: 4115,
                    Id: '156',
                    TestName: 'The code an editor tries is kept under its hash, with its language and its runtime',
                    Url: '/sites/functions/$admin_path/is-server-ready',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ code: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('async def main(g): return 1', S.ML.m.GeneralUtils.getCommunicationSecretAM()), a: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('CUSTOM_APIS', S.ML.m.GeneralUtils.getCommunicationSecretAM()), n: 'false', l: 'Python', r: 'python3' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const hash = S.ML.m.EncryptionUtilsAM.getDecryptedStringAESRandom(resp.data.data, S.ML.m.GeneralUtils.getCommunicationSecretAM()); expect(hash.length).to.be.above(8); expect(hash).to.match(/^[0-9a-zA-Z_-]+$/);`,
                    // @formatter:on
                },
            {
                    No: 4116,
                    Id: '157',
                    TestName: 'Code to try which can not be read is refused',
                    Url: '/sites/functions/$admin_path/is-server-ready',
                    Body: { code: 'plain', a: 'plain' },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to decrypt sent data.');`,
                    // @formatter:on
                },
                 {
                    No: 4117,
                    Id: '158',
                    TestName: 'The private tokens the API Testing page asks for, encrypted for the way',
                    Url: '/sites/api-users/token/is-server-ready-t',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ data: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom({ isPrvTknReq: true, 'x-am-authorization': ST.g.apiUser._id.toString(), 'x-am-user-authorization': 'someone', 'x-custom-authorization': 'as-it-is' }, S.ML.m.GeneralUtils.getCommunicationSecretAM()) })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const tokens = JSON.parse(S.ML.m.EncryptionUtilsAM.getDecryptedStringAESRandom(resp.data, S.ML.m.GeneralUtils.getCommunicationSecretAM())); expect(tokens['x-am-authorization'].split('.').length).eql(3); expect(tokens['x-am-user-authorization'].split('.').length).eql(3); expect(tokens['x-custom-authorization']).eql('as-it-is');`,
                    // @formatter:on
                },
               {
                    No: 4118,
                    Id: '159',
                    TestName: 'What can not be read asks no private token',
                    Url: '/sites/api-users/token/is-server-ready-t',
                    Body: { data: 'plain' },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("reading 'isPrvTknReq'");`,
                    // @formatter:on
                },
                 {
                    No: 4119,
                    Id: '160',
                    TestName: 'The users of the tables an API can be tried as',
                    Url: '/sites/api-users/token/user-authorization-user-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ data: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom({ isPrvTknReq: true, apiCategory: 'INSTANCES', api: { instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers', id: 'SCHEMA_GET_ALL' } }, S.ML.m.GeneralUtils.getCommunicationSecretAM()) })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.users).to.be.an('array');`,
                    // @formatter:on
                },
                 {
                    No: 4120,
                    Id: '161',
                    TestName: 'The users an API of another kind can be tried as : none',
                    Url: '/sites/api-users/token/user-authorization-user-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ data: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom({ isPrvTknReq: true, apiCategory: 'SCHEDULERS', api: { id: 'x' } }, S.ML.m.GeneralUtils.getCommunicationSecretAM()) })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.users).to.be.an('array');`,
                    // @formatter:on
                },
              {
                    No: 4127,
                    Id: '168',
                    TestName: 'The columns of a table an index can be made of',
                    Url: '/sites/instances/$admin_path/get-index-fields',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'customers' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(1); expect(resp.data.first_name).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 4128,
                    Id: '169',
                    TestName: 'The columns of a table of an instance which is not there',
                    Url: '/sites/instances/$admin_path/get-index-fields',
                    Body: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("reading 'name'");`,
                    // @formatter:on
                },
                {
                    No: 4130,
                    Id: '171',
                    TestName: 'The declarations of the tables as the code of a file of interfaces',
                    Url: '/sites/instances/$admin_path/get-generated-interface-code',
                    Body: { _id: 'db-interfaces.ts' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data).some(name => name.endsWith('db-interfaces.d.ts'))).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4131,
                    Id: '172',
                    TestName: 'Another file of interfaces has no code',
                    Url: '/sites/instances/$admin_path/get-generated-interface-code',
                    Body: { _id: 'another.ts' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4132,
                    Id: '173',
                    TestName: 'The packages which are installed',
                    Url: '/sites/instances/settings/get-installed-packages-and-schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ adminId: ST.g.adminUser._id.toString() })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.tpNpmPackageAndVersion).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4133,
                    Id: '174',
                    TestName: 'The APIs which let a socket connect',
                    Url: '/sites/web-socket-events/$admin_path/web-socket-user-can-connect-api-list',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4134,
                    Id: '175',
                    TestName: 'The listeners of an event which is not there',
                    Url: '/sites/am-events/$admin_path/0123456789abcdef01234567/events-api-list-arr',
                    Body: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("reading 'eventListeners'");`,
                    // @formatter:on
                },
                {
                    No: 4135,
                    Id: '176',
                    TestName: 'The listeners of what is no id of an event',
                    Url: '/sites/am-events/$admin_path/PRE_SAVE/events-api-list-arr',
                    Body: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].name).eql('CastError');`,
                    // @formatter:on
                },
                {
                    No: 4138,
                    Id: '179',
                    TestName: 'The lines the code of the account printed',
                    Url: '/sites/instances/$admin_path/get-console-logs',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 4139,
                    Id: '180',
                    TestName: 'The names of the secrets a connection string can name',
                    Url: '/sites/instances/$admin_path/get-connection-string-secret',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.some(item => item.name === 'common.secret' && item.value === 'common.secret')).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4140,
                    Id: '181',
                    TestName: 'The schemas a diagram is drawn of',
                    Url: '/sites/instances/$admin_path/get-diagram-image',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.at.least(1); for (const schema of resp.data) { expect(schema.collectionName).to.be.a('string'); expect(schema.propertiesCode).to.be.a('string'); }`,
                    // @formatter:on
                },
                {
                    No: 4141,
                    Id: '182',
                    TestName: 'The storage of a database of an instance which is not there',
                    Url: '/sites/instances/$admin_path/get-database-compact-stats',
                    Body: {},
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to get instance with name");`,
                    // @formatter:on
                },
                {
                    No: 4142,
                    Id: '183',
                    TestName: 'The columns MongoDB holds in a table : what a schema is made of',
                    Url: '/sites/instances/$admin_path/$ins/inventory/customers/get-schema',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString()); finalUrl = finalUrl.replace('$ins', ST.g.instances.mongodb.name);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.fields.find(field => field.name === '_id').type).eql('ObjectId'); expect(resp.data.fields.some(field => field.name === 'customer_id' && JSON.stringify(field.type).includes('Number'))).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4143,
                    Id: '184',
                    TestName: 'The schemas of tables need a list',
                    Url: '/sites/instances/$admin_path/schemas',
                    Body: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('insDbArr is not iterable');`,
                    // @formatter:on
                },
                {
                    No: 4144,
                    Id: '185',
                    TestName: 'The settings of the installation are of the root user : an administrator does not read them',
                    Url: '/sites/root-user-settings/get-root-user-settings',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4201,
                    Id: '185A',
                    TestName: 'The settings of the installation, read with the token of the process',
                    Url: '/sites/root-user-settings/get-root-user-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (const key of ['maxLogsCount', 'jwtTokenExpiresInSeconds', 'active']) expect(resp.data, key).to.have.property(key);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['root_max_logs'] = resp.data.maxLogsCount;`,
                    // @formatter:on
                },
                {
                    No: 4145,
                    Id: '186',
                    TestName: 'An administrator does not check settings of the installation',
                    Url: '/sites/root-user-settings/verify-root-user-settings',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4202,
                    Id: '186A',
                    TestName: 'Settings of the installation which change nothing are found well',
                    Url: '/sites/root-user-settings/verify-root-user-settings',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ logDatabaseConnectionMessage: '', externalRedisSettingsJsonMessage: '', logRemoveSchedulerIntervalMessage: '' });`,
                    // @formatter:on
                },
                {
                    No: 4203,
                    Id: '186B',
                    TestName: 'An administrator does not save the settings of the installation : nothing is written',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: { maxLogsCount: 1 },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.maxLogsCount = (this.temp['root_max_logs'] || 0) + 1;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4205,
                    Id: '186D',
                    TestName: 'The settings an administrator tried to save were not saved',
                    Url: '/sites/root-user-settings/get-root-user-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.maxLogsCount).eql(this.temp['root_max_logs']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['root_max_logs'];`,
                    // @formatter:on
                },
                {
                    No: 4206,
                    Id: '186E',
                    TestName: 'A pipeline of an administrator stays in the collection of its route : the settings of the root user are not one $lookup away',
                    Url: '/sites/groups/aggregate',
                    Body: [{ $limit: 1 }, { $lookup: { from: 'am_root_user_settings', pipeline: [], as: 'settings' } }],
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("The stage '$lookup' reads another collection : only the root user can use it.");`,
                    // @formatter:on
                },
                {
                    No: 4207,
                    Id: '186F',
                    TestName: 'A pipeline which stays in its collection is answered to an administrator',
                    Url: '/sites/groups/aggregate',
                    Body: [{ $match: { name: 'am-sheet-52-no-such-group' } }, { $count: 'groups' }],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 4208,
                    Id: '186G',
                    TestName: 'Nobody writes through a pipeline, not even with the token of the process',
                    Url: '/sites/groups/aggregate',
                    Body: [{ $match: { name: 'am-sheet-52-no-such-group' } }, { $out: 'am_sheet_52_never_made' }],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("The stage '$out' writes : a pipeline of this route only reads.");`,
                    // @formatter:on
                },
                {
                    No: 4209,
                    Id: '186H',
                    TestName: 'The people an administrator lists are its own account : itself and the developers it added, nobody of another account',
                    Url: '/sites/users/query',
                    Body: { find: {}, limit: 10000 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const mine = ST.g.adminUser._id.toString(); expect(resp.data.map(person => person._id)).to.include(mine); expect(resp.data.map(person => person._id)).to.not.include(ST.g.adminUserJohn._id.toString()); for (const person of resp.data) { expect(person._id === mine || person.user === mine, person.email).eql(true); expect(person.userType, person.email).to.not.eql('ROOT'); }`,
                    // @formatter:on
                },
                {
                    No: 4210,
                    Id: '186I',
                    TestName: 'The secrets of another account are found with the token of the process',
                    Url: '/sites/secrets/query',
                    Body: { find: { user: '$john' } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.greaterThan(0); for (const secret of resp.data) expect(secret.user).eql(ST.g.adminUserJohn._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['other_secret'] = { _id: resp.data[0]._id, name: resp.data[0].name, updatedAt: resp.data[0].updatedAt };`,
                    // @formatter:on
                },
                {
                    No: 4211,
                    Id: '186J',
                    TestName: 'An administrator is not listed the secrets of another account, whatever its filter names',
                    Url: '/sites/secrets/query',
                    Body: { find: { $or: [{ user: '$john' }, { _id: '$secret' }] } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.find.$or[0].user = ST.g.adminUserJohn._id.toString(); body.find.$or[1]._id = this.temp['other_secret']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 4212,
                    Id: '186K',
                    TestName: 'An administrator counts none of the secrets of another account',
                    Url: '/sites/secrets/count',
                    Body: { user: '$john' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 4213,
                    Id: '186L',
                    TestName: 'The secrets an administrator lists without a filter are its own',
                    Url: '/sites/secrets/query',
                    Body: { find: {}, limit: 10000 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.greaterThan(0); for (const secret of resp.data) expect(secret.user, secret.name).eql(ST.g.adminUser._id.toString());`,
                    // @formatter:on
                },
                {
                    No: 4214,
                    Id: '186M',
                    TestName: 'A pipeline of an administrator starts with the documents of its account',
                    Url: '/sites/secrets/aggregate',
                    Body: [{ $group: { _id: '$user' } }],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([{ _id: ST.g.adminUser._id.toString() }]);`,
                    // @formatter:on
                },
                {
                    No: 4215,
                    Id: '186N',
                    TestName: 'A secret of another account is not read by its id',
                    Url: '/sites/secrets/$id',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', this.temp['other_secret']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This document belongs to another account.');`,
                    // @formatter:on
                },
                {
                    No: 4216,
                    Id: '186O',
                    TestName: 'A secret of another account is not changed',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: { name: 'am-sheet-52-taken' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', this.temp['other_secret']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This document belongs to another account.');`,
                    // @formatter:on
                },
                {
                    No: 4217,
                    Id: '186P',
                    TestName: 'A secret of another account is not removed',
                    Url: '/sites/secrets/$id',
                    Method: 'delete',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', this.temp['other_secret']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This document belongs to another account.');`,
                    // @formatter:on
                },
                {
                    No: 4218,
                    Id: '186Q',
                    TestName: 'A delete by query of an administrator removes nothing of another account',
                    Url: '/sites/secrets/query/delete',
                    Body: { user: '$john' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedCount).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 4219,
                    Id: '186R',
                    TestName: 'Nothing is saved for another account',
                    Url: '/sites/groups',
                    Body: { user: '$john', name: 'am-sheet-52-planted', apisRegex: { allInstances: true } },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("A document can only be saved for your own account : its 'user' names another one.");`,
                    // @formatter:on
                },
                {
                    No: 4220,
                    Id: '186S',
                    TestName: 'Another administrator is not read, and not removed',
                    Url: '/sites/users/$id',
                    Method: 'delete',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', ST.g.adminUserJohn._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This document belongs to another account.');`,
                    // @formatter:on
                },
                {
                    No: 4221,
                    Id: '186T',
                    TestName: 'What an administrator tried on another account changed nothing there',
                    Url: '/sites/secrets/query',
                    Body: { find: { user: '$john' } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const kept = resp.data.find(secret => secret._id === this.temp['other_secret']._id); expect(kept, 'the secret is there').to.be.an('object'); expect({ name: kept.name, updatedAt: kept.updatedAt }).eql({ name: this.temp['other_secret'].name, updatedAt: this.temp['other_secret'].updatedAt });`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['other_secret'];`,
                    // @formatter:on
                },
                {
                    No: 4222,
                    Id: '186U',
                    TestName: 'A page of another account is not asked for by its path : the list of its custom APIs',
                    Url: '/sites/functions/$john_path/custom-api-list-arr',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4223,
                    Id: '186V',
                    TestName: 'A page of another account : the changes of its repository of git',
                    Url: '/sites/git/$john_path/get-git-status',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4224,
                    Id: '186W',
                    TestName: 'A page of another account : the last run of its test cases',
                    Url: '/sites/am-test-cases/$john_path/run/last',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4226,
                    Id: '186Y',
                    TestName: 'A page of another account : its security report',
                    Url: '/sites/am-security-reports/$john_path/report',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4228,
                    Id: '186ZA',
                    TestName: 'A page of another account : the callers of its deployment hook',
                    Url: '/sites/deployment-hooks/$john_path/get-list-of-recent-hits-from-ips',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4229,
                    Id: '186ZB',
                    TestName: 'A page of another account : the tree of its schemas',
                    Url: '/sites/instances/$john_path/get-all-schemas-tree',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4230,
                    Id: '186ZC',
                    TestName: 'A page of another account : what its code printed',
                    Url: '/sites/instances/$john_path/get-console-logs',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4232,
                    Id: '186ZE',
                    TestName: 'The dashboard of another account is not asked for by its id',
                    Url: '/sites/admin-dashboards/get-admin-dashboard/$john_id',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4233,
                    Id: '186ZF',
                    TestName: 'The declarations of the tables of another account are not asked for by its id',
                    Url: '/sites/types/$john_id/db-interfaces',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4234,
                    Id: '186ZG',
                    TestName: 'The declarations of the utility classes of another account are not asked for either',
                    Url: '/sites/types/$john_id/utility-class-types',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4235,
                    Id: '186ZH',
                    TestName: 'A path which names no account is the path of nobody',
                    Url: '/sites/functions/root/custom-api-list-arr',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4236,
                    Id: '186ZI',
                    TestName: 'The declarations of an account are not given without a token of the panel',
                    Url: '/sites/types/$admin_id/db-interfaces',
                    Body: {},
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'authorization' header.");`,
                    // @formatter:on
                },
                {
                    No: 4237,
                    Id: '186ZJ',
                    TestName: 'The files a sandbox is made from stay open : they are the same for everybody',
                    Url: '/sites/types/get-default-dockerfile',
                    Body: {},
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4238,
                    Id: '186ZK',
                    TestName: 'The token of the process asks the pages of any account',
                    Url: '/sites/functions/$john_path/custom-api-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4239,
                    Id: '186ZL',
                    TestName: 'An account a body names is the one of the person : the packages of another account',
                    Url: '/sites/instances/settings/get-installed-packages-and-schemas',
                    Body: { adminId: '$john' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.adminId = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4240,
                    Id: '186ZM',
                    TestName: 'The packages of its own account',
                    Url: '/sites/instances/settings/get-installed-packages-and-schemas',
                    Body: { adminId: '$admin' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.tpNpmPackageAndVersion).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4241,
                    Id: '186ZN',
                    TestName: 'A connection is not tried with the secrets of another account',
                    Url: '/sites/instances/test-instance',
                    Body: { name: 'am-sheet-52', type: 'MONGO_DB', user: '$john' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4242,
                    Id: '186ZO',
                    TestName: 'An example of a request is not made from the tables of another account',
                    Url: '/sites/instances/generate-payload-for-api',
                    Body: { adminId: '$john', categoryId: 'INSTANCES', api: {}, type: 'OBJECT', rowsCount: 1 },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.adminId = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4243,
                    Id: '186ZP',
                    TestName: 'A new name is not made unlike the items of another account',
                    Url: '/sites/instances/get-default-content?apiCategory=CUSTOM_APIS&user=$john_id',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4244,
                    Id: '186ZQ',
                    TestName: 'The pages of its own account answer as before',
                    Url: '/sites/functions/$admin_path/custom-api-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4278,
                    Id: '186ZR',
                    TestName: 'The page of the updates asks who sends a form before it reads the form : nobody',
                    Url: '/sites/instances/$admin_path/deploy-api-maker',
                    Body: {},
                    Headers: {
                        'content-type': 'multipart/form-data; boundary=form',
                        authorization: '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'authorization' header.");`,
                    // @formatter:on
                },
                {
                    No: 4279,
                    Id: '186ZS',
                    TestName: 'The page of the updates asks who sends a form before it reads the form : a person of another account',
                    Url: '/sites/instances/$john_path/deploy-api-maker',
                    Body: {},
                    Headers: {
                        'content-type': 'multipart/form-data; boundary=form',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4442,
                    Id: '186ZT',
                    TestName: 'The settings of the servers on the page Deployment settings are of the root user : an administrator does not read them',
                    Url: '/sites/root-user-settings/server-configuration',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4443,
                    Id: '186ZU',
                    TestName: 'The settings of the servers, read with the token of the process : the catalog of every setting, the ones the page does not show, and what each server says',
                    Url: '/sites/root-user-settings/server-configuration',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.catalog.settings.length).to.be.greaterThan(25); expect(resp.data.catalog.groups.map(group => group.key)).to.include.members(['security', 'apiSecurity']); const hidden = resp.data.catalog.settings.filter(setting => setting.hidden).map(setting => setting.path); expect(hidden).to.include.members(['redisInternal.nodes', 'sandbox.imageName.sandboxNode', 'db.mongo.default_port', 'defaultCreation.apiUserPass']); expect(hidden).to.not.include('sandbox.sandboxReqTimeout'); expect(resp.data.servers.length).to.be.greaterThan(0); const timeout = resp.data.servers[0].settings.find(row => row.path === 'sandbox.sandboxReqTimeout'); expect(timeout).to.have.property('origin'); expect(resp.data.values).to.be.an('array');`,
                    // @formatter:on
                },
                {
                    No: 4444,
                    Id: '186ZV',
                    TestName: 'An administrator does not save the settings of the servers',
                    Url: '/sites/root-user-settings/server-configuration',
                    Method: 'put',
                    Body: { values: [{ path: 'sandbox.sandboxReqTimeout', value: 9000 }] },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4445,
                    Id: '186ZW',
                    TestName: 'A value out of the range of a setting, a setting of the .env file of each server and a setting which is not used any more are said : nothing is checked on the servers',
                    Url: '/sites/root-user-settings/server-configuration/check',
                    Body: { values: [{ path: 'uploadedFileRemoveOlderThanThisTimeInSeconds', value: 10 }, { path: 'port', value: 38246 }, { path: 'processTitle', value: 'x' }] },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.problems).eql(["'uploadedFileRemoveOlderThanThisTimeInSeconds' must be between 60 and 864000.", "'port' is no known setting.", "'processTitle' is no known setting."]); expect(resp.data.servers).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 4446,
                    Id: '186ZX',
                    TestName: 'A change is checked on every server : each says where the value would come from after a restart',
                    Url: '/sites/root-user-settings/server-configuration/check',
                    Body: { values: [{ path: 'sandbox.sandboxReqTimeout', value: 9000 }] },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.problems).eql([]); const row = resp.data.servers[0].settings.find(item => item.path === 'sandbox.sandboxReqTimeout'); expect(row).to.have.property('nextOrigin'); expect(['configured', 'envFile', 'environment', 'commandLine']).to.include(row.nextOrigin);`,
                    // @formatter:on
                },
                {
                    No: 4447,
                    Id: '186ZY',
                    TestName: 'A file which is no export of the settings of the servers is refused',
                    Url: '/sites/root-user-settings/server-configuration/import',
                    Body: { file: { format: 'something else', settings: {} } },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This file is no exported server configuration.');`,
                    // @formatter:on
                },
                {
                    No: 4448,
                    Id: '186ZZ',
                    TestName: 'An administrator does not restart the servers',
                    Url: '/sites/root-user-settings/server-configuration/restart',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Only the root user can read or change the root user settings.');`,
                    // @formatter:on
                },
                {
                    No: 4146,
                    Id: '187',
                    TestName: 'The declarations of the utility classes written in TypeScript',
                    Url: '/sites/types/$admin_id/utility-class-types',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4147,
                    Id: '188',
                    TestName: 'The declarations every editor of TypeScript starts with',
                    Url: '/sites/types/$admin_id/get-common-types-from-be',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data['file:///node_modules/@types/node/package.json']).contains('@types/node'); expect(Object.keys(resp.data).length).to.be.above(10);`,
                    // @formatter:on
                },
                {
                    No: 4286,
                    Id: '188B',
                    TestName: 'The editors are told the tables of the account with their columns',
                    Url: '/sites/types/$admin_id/language-types',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data)).eql(['tables']); expect(resp.data.tables[ST.g.instances.mongodb.name].inventory.customers).to.be.an('object');`,
                    // @formatter:on
                    PostHook: `this.temp['language_types'] = resp.data;`,
                },
                {
                    No: 4287,
                    Id: '188C',
                    TestName: 'The tables told to the editors are the tables of db-interfaces, and their columns the properties of its interfaces',
                    Url: '/sites/types/$admin_id/db-interfaces',
                    Body: {},
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const tables = this.temp['language_types'].tables; const file = resp[Object.keys(resp).find(name => name.endsWith('db-interfaces.d.ts'))]; const customers = tables[ST.g.instances.mongodb.name].inventory.customers; expect(Object.keys(customers).length).to.be.above(2); let count = 0; for (const [instance, databases] of Object.entries(tables)) { expect(file, instance).contains("'" + instance + "': {"); for (const [database, ofDatabase] of Object.entries(databases)) { expect(file, instance + '.' + database).contains("'" + database + "': {"); for (const [table, columns] of Object.entries(ofDatabase)) { count++; expect(file, instance + '.' + database + '.' + table).contains("'" + table + "': "); for (const [column, told] of Object.entries(columns)) expect(told.type, table + '.' + column).to.be.a('string').and.not.eql(''); } } } expect(count).to.be.above(3); for (const column of Object.keys(customers)) expect(file.includes(' ' + column + '?: ') || file.includes(' ' + column + ': ') || file.includes("'" + column + "'"), column).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4288,
                    Id: '188D',
                    TestName: 'The tables the editors are told are not asked for another account',
                    Url: '/sites/types/$john_id/language-types',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4289,
                    Id: '188E',
                    TestName: 'The tables the editors are told are not given without a token of the panel',
                    Url: '/sites/types/$admin_id/language-types',
                    Body: {},
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'authorization' header.");`,
                    // @formatter:on
                },
                {
                    No: 4290,
                    Id: '188F',
                    TestName: 'The token of the process asks it for any account : the tables are the ones of the account',
                    Url: '/sites/types/$john_id/language-types',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(Object.keys(resp.data)).eql(['tables']); expect(resp.data.tables).to.be.an('object');`,
                    // @formatter:on
                },
                {
                    No: 4363,
                    Id: '188H',
                    TestName: 'What the editors of settings are given in place of the packages : the declarations of what settings find, and nothing else of Node.js',
                    Url: '/sites/types/$admin_id/settings-types',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        // One file, where the editors look for declarations.
                        expect(Object.keys(resp.data)).eql(['file:///node_modules/@types/api-maker-settings/index.d.ts']);
                        const declared = resp.data['file:///node_modules/@types/api-maker-settings/index.d.ts'];
                        // The modules settings have, with and without node: , and no other.
                        const modules = [...declared.matchAll(/^declare module '([^']+)'/gm)].map((found) => found[1]);
                        expect(modules).eql(['buffer', 'node:buffer', 'crypto', 'node:crypto', 'util', 'node:util']);
                        // What settings find besides JavaScript itself.
                        const names = [...new Set([...declared.matchAll(/^declare (?:const|let|function) ([A-Za-z_$]+)/gm)].map((found) => found[1]))];
                        expect(names).eql(['Buffer', 'crypto', 'TextEncoder', 'TextDecoder', 'console', 'setTimeout', 'setInterval', 'setImmediate', 'clearTimeout', 'clearInterval', 'clearImmediate', 'queueMicrotask', 'process', 'global', 'module', 'exports', '__filename', '__dirname', 'require']);
                        expect(declared).contains("export type HashName = 'md5' | 'sha1' | 'sha256' | 'sha384' | 'sha512';");
                        // Nothing of what a sandbox has and settings have not : the declarations of Node.js are another page.
                        for (const none of ["declare module 'fs'", "declare module 'path'", "declare module 'http'", 'readFileSync', 'declare namespace NodeJS', 'fetch(', 'class URL', 'lodash']) expect(declared, none).to.not.contain(none);
                        this.temp['settings_types'] = resp.data;
                    `,
                    // @formatter:on
                },
                {
                    No: 4364,
                    Id: '188I',
                    TestName: 'What the editors of settings are given is not asked for another account',
                    Url: '/sites/types/$john_id/settings-types',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                {
                    No: 4365,
                    Id: '188J',
                    TestName: 'What the editors of settings are given is not given without a token of the panel',
                    Url: '/sites/types/$admin_id/settings-types',
                    Body: {},
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'authorization' header.");`,
                    // @formatter:on
                },
                {
                    No: 4366,
                    Id: '188K',
                    TestName: 'The token of the process asks it for any account : what settings find is the same for every account',
                    Url: '/sites/types/$john_id/settings-types',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath).replace('$john_id', ST.g.adminUserJohn._id.toString()).replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(this.temp['settings_types']); delete this.temp['settings_types'];`,
                    // @formatter:on
                },
                {
                    No: 4148,
                    Id: '189',
                    TestName: 'What a new custom API starts as',
                    Url: '/sites/instances/get-default-content',
                    Method: 'get',
                    QueryParams: { apiCategory: 'CUSTOM_APIS' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('async function main(g: T.IAMGlobal)'); expect(resp.data).contains('module.exports = main;');`,
                    // @formatter:on
                },
                {
                    No: 4150,
                    Id: '191',
                    TestName: 'What is of no kind starts as nothing',
                    Url: '/sites/instances/get-default-content',
                    Method: 'get',
                    QueryParams: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4151,
                    Id: '192',
                    TestName: 'A search of npm needs a text',
                    Url: '/sites/npm/search',
                    Method: 'get',
                    QueryParams: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("'text' query parameter is required");`,
                    // @formatter:on
                },
                {
                    No: 4152,
                    Id: '193',
                    TestName: 'The logs of the processes of the servers',
                    Url: '/sites/instances/$admin_path/get-all-native-process-logs',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.at.least(1); expect(resp.data[0].operationType).eql('SHARE_NATIVE_PROCESS_LOGS'); expect(resp.data[0].nativeProcessLogsText).to.be.a('string');`,
                    // @formatter:on
                },
                {
                    No: 4153,
                    Id: '194',
                    TestName: 'A deployment hook needs its credentials',
                    Url: '/sites/deploy/$admin_path/not-a-hook',
                    Method: 'get',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide valid credentials for deployment hook.');`,
                    // @formatter:on
                },
                {
                    No: 4154,
                    Id: '195',
                    TestName: 'A key of redis is kept, with a value and its seconds',
                    Url: '/sites/instances/save-redis-keys',
                    Body: { keyName: 'am-sheet-52:kept', redisCodeStr: { a: 1, b: ['x'] }, ttl: 60 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4155,
                    Id: '196',
                    TestName: 'The value of the key and the seconds it has left',
                    Url: '/sites/instances/get-redis-value',
                    Body: { data: 'am-sheet-52:kept' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.value).eql({ a: 1, b: ['x'] }); expect(resp.data.ttl).to.be.within(1, 60);`,
                    // @formatter:on
                },
                {
                    No: 4156,
                    Id: '197',
                    TestName: 'The key is in the tree of the keys',
                    Url: '/sites/instances/get-redis-keys-tree',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `const node = resp.data.find(item => item.text === 'am-sheet-52'); expect(node._id).eql('am-sheet-52'); expect(node.items.map(item => item._id)).eql(['am-sheet-52:kept']);`,
                    // @formatter:on
                },
                {
                    No: 4157,
                    Id: '198',
                    TestName: 'The key is given another value, for seconds which are rounded up',
                    Url: '/sites/instances/update-redis-keys',
                    Method: 'put',
                    Body: { keyName: 'am-sheet-52:kept', redisCodeStr: 'a text', ttl: -120.2 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4158,
                    Id: '199',
                    TestName: 'The value it has now',
                    Url: '/sites/instances/get-redis-value',
                    Body: { data: 'am-sheet-52:kept' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.value).eql('a text'); expect(resp.data.ttl).to.be.within(61, 121);`,
                    // @formatter:on
                },
                {
                    No: 4159,
                    Id: '200',
                    TestName: 'The keys which start with a name are removed',
                    Url: '/sites/instances/redis-keys-delete',
                    Body: { data: ['am-sheet-52:kept'] },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 4160,
                    Id: '201',
                    TestName: 'A key which is gone has no value',
                    Url: '/sites/instances/get-redis-value',
                    Body: { data: 'am-sheet-52:kept' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ ttl: -2 });`,
                    // @formatter:on
                },
                {
                    No: 4161,
                    Id: '202',
                    TestName: 'Removing keys needs their names',
                    Url: '/sites/instances/redis-keys-delete',
                    Body: {},
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('keys is not iterable');`,
                    // @formatter:on
                },
                {
                    No: 4162,
                    Id: '203',
                    TestName: 'A Dockerfile needs a family of languages',
                    Url: '/sites/sandbox/dockerfile-preview',
                    Body: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("'' is no family of languages.");`,
                    // @formatter:on
                },
                {
                    No: 4163,
                    Id: '204',
                    TestName: 'The Dockerfile the sandbox of javascript is built from',
                    Url: '/sites/sandbox/dockerfile-preview',
                    Body: { family: 'javascript' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dockerfile).contains('FROM ');`,
                    // @formatter:on
                },
                {
                    No: 4169,
                    Id: '210',
                    TestName: 'The versions of a package need a registry',
                    Url: '/sites/sandbox/packages/versions',
                    Method: 'get',
                    QueryParams: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('is no registry of packages. Ask npm.');`,
                    // @formatter:on
                },
                {
                    No: 4170,
                    Id: '211',
                    TestName: 'A search of packages without a text asks no registry',
                    Url: '/sites/sandbox/packages/search',
                    Method: 'get',
                    QueryParams: { registry: 'npm', q: '  ' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ registry: 'npm', packages: [] });`,
                    // @formatter:on
                },
                {
                    No: 4171,
                    Id: '212',
                    TestName: 'The versions of a runtime need a runtime',
                    Url: '/sites/sandbox/runtime-versions',
                    Method: 'get',
                    QueryParams: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("'' is no known runtime.");`,
                    // @formatter:on
                },
                {
                    No: 4172,
                    Id: '213',
                    TestName: 'What is no token renews nothing',
                    Url: '/sites/users/refresh-token',
                    Body: { refreshToken: 'not.a.token' },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].name).eql('JsonWebTokenError'); expect(resp.errors[0].message).eql('invalid token');`,
                    // @formatter:on
                },
                 {
                    No: 4173,
                    Id: '214',
                    TestName: 'Private tokens are made only for the page which asks as it asks : nothing is answered',
                    Url: '/sites/api-users/token/is-server-ready-t',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ data: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom({ isPrvTknReq: false }, S.ML.m.GeneralUtils.getCommunicationSecretAM()) })`,
                    // @formatter:on
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.success).eql(undefined); expect(resp.data).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 4176,
                    Id: '217',
                    TestName: 'What compacting a database of MongoDB would free, table by table',
                    Url: '/sites/instances/$admin_path/get-database-compact-stats',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mongodb.name, database: 'inventory' })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql(ST.g.instances.mongodb.name); expect(resp.data.database).eql('inventory'); expect(resp.data.collections.length).to.be.at.least(1); expect(resp.data.isCompacted).eql(false); expect(resp.data.totalStorageSizeBefore).to.be.a('number');`,
                    // @formatter:on
                },
                {
                    No: 4177,
                    Id: '218',
                    TestName: 'Only a database of MongoDB is compacted',
                    Url: '/sites/instances/$admin_path/get-database-compact-stats',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mysql_8.name, database: 'inventory' })`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Database compact is supported on MongoDB instances only.');`,
                    // @formatter:on
                },
                {
                    No: 4178,
                    Id: '219',
                    TestName: 'The schemas of tables : the ones which have one',
                    Url: '/sites/instances/$admin_path/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `([{ instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', name: 'customers' }, { instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', name: 'no_such_table' }])`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1); expect(resp.data[0].collectionName).eql('customers'); expect(resp.data[0].instanceName).eql(ST.g.instances.mongodb.name); expect(resp.data[0].propertiesCode).contains('let schema: ISchemaType');`,
                    // @formatter:on
                },
                {
                    No: 4184,
                    Id: '225',
                    TestName: 'What a new listener of an event starts as',
                    Url: '/sites/instances/get-default-content',
                    Method: 'get',
                    QueryParams: { apiCategory: 'EVENTS' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('module.exports = main;');`,
                    // @formatter:on
                },
                {
                    No: 4185,
                    Id: '226',
                    TestName: 'A utility class of TypeScript starts in the panel : the backend has nothing for it',
                    Url: '/sites/instances/get-default-content',
                    Method: 'get',
                    QueryParams: { apiCategory: 'UTILITY_CLASS' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4186,
                    Id: '227',
                    TestName: 'The dashboard of nobody is not shown to a person : it asks for its own',
                    Url: '/sites/admin-dashboards/get-admin-dashboard/0123456789abcdef01234567',
                    Method: 'get',
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("This page belongs to another account");`,
                    // @formatter:on
                },
                {
                    No: 4187,
                    Id: '228',
                    TestName: 'A runtime API Maker does not know has no versions',
                    Url: '/sites/sandbox/runtime-versions',
                    Method: 'get',
                    QueryParams: { runtime: 'python3' },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("'python3' is no known runtime.");`,
                    // @formatter:on
                },
                {
                    No: 4188,
                    Id: '229',
                    TestName: 'An authenticator app is linked from a secret, its address and its QR code : nothing is kept yet',
                    Url: '/sites/users/mfa/setup-totp',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.secret).to.match(/^[A-Z2-7]{16,}$/); expect(resp.data.uri.startsWith('otpauth://totp/')).eql(true); expect(resp.data.uri).contains('secret=' + resp.data.secret); expect(resp.data.qrSvg).contains('<svg');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['totp_secret'] = resp.data.secret;`,
                    // @formatter:on
                },
                {
                    No: 4189,
                    Id: '230',
                    TestName: 'Linking an app without its secret : the setup is gone',
                    Url: '/sites/users/mfa/confirm-totp',
                    Body: { code: '123456' },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('The authenticator setup has expired. Please start again.');`,
                    // @formatter:on
                },
                {
                    No: 4190,
                    Id: '231',
                    TestName: 'Linking an app with a code which is none of its secret',
                    Url: '/sites/users/mfa/confirm-totp',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ secret: this.temp['totp_secret'], code: 'not-a-code' })`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('That code is not correct. Check your authenticator app and try again.');`,
                    // @formatter:on
                },
                {
                    No: 4191,
                    Id: '232',
                    TestName: 'Nothing was linked by a wrong code',
                    Url: '/sites/users/mfa/status',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.totpEnabled).eql(false); expect(resp.data.totpConfirmedAt).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 4192,
                    Id: '233',
                    TestName: 'An app which is not linked is not unlinked (or the root user requires one)',
                    Url: '/sites/users/mfa/disable-totp',
                    Body: { code: 'not-a-code' },
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect([400, 403]).contains(resp.httpStatus); expect(resp.errors[0].message).to.match(/No authenticator app is linked to this account\.|requires an authenticator app/);`,
                    // @formatter:on
                },
                {
                    No: 4193,
                    Id: '234',
                    TestName: 'The second step of a sign in needs its challenge',
                    Url: '/sites/users/mfa/verify',
                    Body: { mfaToken: 'no-such-challenge', method: 'TOTP', code: '123456' },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Your verification session has expired. Please sign in again.');`,
                    // @formatter:on
                },
                {
                    No: 4195,
                    Id: '236',
                    TestName: 'The second factors of nobody : the token of the process names no person',
                    Url: '/sites/users/mfa/status',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to identify the signed in user.');`,
                    // @formatter:on
                },
                {
                    No: 4196,
                    Id: '237',
                    TestName: 'The second factors of a person the process names',
                    Url: '/sites/users/mfa/status',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl += '?userId=' + ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.email).eql(S.resolveJson5(ST.json.test_admin_user).email); expect(resp.data.totpEnabled).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 5462,
                    Id: '241',
                    TestName: 'What compacting every database of a MongoDB instance would free, table by table',
                    Url: '/sites/instances/$admin_path/get-instance-compact-stats',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mongodb.name })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql(ST.g.instances.mongodb.name); expect(resp.data.isCompacted).eql(false); expect(resp.data.databaseCount).eql(resp.data.databases.length); expect(resp.data.databases.map(o => o.name)).to.include('inventory'); expect(resp.data.collections.length).to.be.at.least(1); for (const collection of resp.data.collections) { expect(collection.database).to.be.a('string'); expect(['admin', 'config', 'local']).not.to.include(collection.database); } const admin = resp.data.databases.find(o => o.name === 'admin'); if (admin) expect(admin.skippedReason).to.be.a('string'); expect(resp.data.totalStorageSizeBefore).to.be.a('number');`,
                    // @formatter:on
                },
                {
                    No: 5463,
                    Id: '242',
                    TestName: 'Compacting every database of a MongoDB instance',
                    Url: '/sites/instances/$admin_path/compact-instance',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mongodb.name })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql(ST.g.instances.mongodb.name); expect(resp.data.isCompacted).eql(true); expect(resp.data.failedDatabaseCount).eql(0); expect(resp.data.compactedCount).to.be.at.least(1); const inventory = resp.data.databases.find(o => o.name === 'inventory'); expect(inventory.compactedCount).to.be.at.least(1); expect(resp.data.totalStorageSizeAfter).to.be.at.most(resp.data.totalStorageSizeBefore); expect(resp.data.durationMS).to.be.a('number');`,
                    // @formatter:on
                },
                {
                    No: 5464,
                    Id: '243',
                    TestName: 'Only an instance of MongoDB is compacted',
                    Url: '/sites/instances/$admin_path/get-instance-compact-stats',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ instanceName: ST.g.instances.mysql_8.name })`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Instance compact is supported on MongoDB instances only.');`,
                    // @formatter:on
                },
                {
                    No: 5465,
                    Id: '244',
                    TestName: 'The storage of an instance which is not there',
                    Url: '/sites/instances/$admin_path/compact-instance',
                    Body: {},
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath).replace('$admin_id', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to get instance with name");`,
                    // @formatter:on
                },
                {
                    No: 6517,
                    Id: 'E1',
                    TestName: 'Engine webhooks : what an earlier run left is removed',
                    Url: '/sites/engine-hooks/query/delete',
                    Body: {
                        find: {
                            hookUrl: 'sheet_engine_hook',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                },
                 {
                    No: 6518,
                    Id: 'E2',
                    TestName: 'Make a webhook : its secret is sent once and never answered',
                    Url: '/sites/engine-hooks',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                        hookSecret: 'the secret of the sheet',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString(); body.hookSecret = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(body.hookSecret, S.ML.m.GeneralUtils.getCommunicationSecretAM());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hookUrl).eql('sheet_engine_hook'); expect(resp.data.hookSecret).to.be.undefined;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['engine_hook_id'] = resp.data._id;`,
                    // @formatter:on
                },
                 {
                    No: 6519,
                    Id: 'E3',
                    TestName: 'The address of a webhook is used once in an account',
                    Url: '/sites/engine-hooks',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                        hookSecret: 'the secret of the sheet',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString(); body.hookSecret = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(body.hookSecret, S.ML.m.GeneralUtils.getCommunicationSecretAM());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This engine webhook address is already used in the system.');`,
                    // @formatter:on
                },
              {
                    No: 6520,
                    Id: 'E4',
                    TestName: 'A webhook needs a secret',
                    Url: '/sites/engine-hooks',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook_2',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide hook secret.');`,
                    // @formatter:on
                },
                {
                    No: 6554,
                    Id: 'E4A',
                    TestName: 'A secret which is not encrypted for the way can not be read : it is no secret',
                    Url: '/sites/engine-hooks',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook_2',
                        hookAccessToken: 'sheet_engine_token',
                        hookSecret: 'not encrypted for the way',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide hook secret.');`,
                    // @formatter:on
                },
                {
                    No: 6521,
                    Id: 'E5',
                    TestName: 'A webhook read : the token, not the secret',
                    Url: '/sites/engine-hooks/$id',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', this.temp['engine_hook_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hookAccessToken).eql('sheet_engine_token'); expect(resp.data.hookSecret).to.be.undefined;`,
                    // @formatter:on
                },
                {
                    No: 6522,
                    Id: 'E6',
                    TestName: 'The list of webhooks has no secret either',
                    Url: '/sites/engine-hooks/query',
                    Body: {
                        find: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(hook => hook._id)).to.include(this.temp['engine_hook_id']); for (const hook of resp.data) expect(hook.hookSecret).to.be.undefined;`,
                    // @formatter:on
                },
                {
                    No: 6523,
                    Id: 'E7',
                    TestName: 'A call without the token and the secret',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        version: 'latest',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'token' and 'secret' of the engine webhook.");`,
                    // @formatter:on
                },
                {
                    No: 6524,
                    Id: 'E8',
                    TestName: 'A wrong secret',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'not the secret',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6525,
                    Id: 'E9',
                    TestName: 'A wrong token : the same answer',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'not_the_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6526,
                    Id: 'E10',
                    TestName: 'A token which is an operator of MongoDB finds nothing',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: {
                            '$ne': '',
                        },
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6527,
                    Id: 'E11',
                    TestName: 'An account which is not there : the same answer',
                    Url: '/sites/engine-update/no_such_account_of_the_sheet/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6528,
                    Id: 'E12',
                    TestName: 'A webhook which is not there : the same answer',
                    Url: '/sites/engine-update/$admin_path/no_such_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6529,
                    Id: 'E13',
                    TestName: 'The right secret (kept encrypted, read back), but no version',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Please provide 'version'");`,
                    // @formatter:on
                },
                {
                    No: 6530,
                    Id: 'E14',
                    TestName: 'By GET, for a tool which only opens an address : the same',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Method: 'GET',
                    QueryParams: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Please provide 'version'");`,
                    // @formatter:on
                },
                {
                    No: 6531,
                    Id: 'E15',
                    TestName: 'A dry run of a version which does not exist : nothing is asked of the servers',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: '0.0.0-no-such-version',
                        dryRun: true,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).to.match(/has no version|has no package|could not be reached/);`,
                    // @formatter:on
                },
                {
                    No: 6532,
                    Id: 'E16',
                    TestName: 'How a run goes, when none ran',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook/status',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This engine webhook started no such run.');`,
                    // @formatter:on
                },
                {
                    No: 6533,
                    Id: 'E17',
                    TestName: 'The status asks for the same credentials',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook/status',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'not the secret',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6534,
                    Id: 'E18',
                    TestName: 'Edited as the page does, without the secret : only one address may call, the secret stays',
                    Url: '/sites/engine-hooks/$id?select=_id',
                    Method: 'PUT',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [
                            {
                                _id: '0123456789abcdef01234567',
                                hookAllowedIP: '203.0.113.9',
                            },
                        ],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString(); finalUrl = finalUrl.replace('$id', this.temp['engine_hook_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['engine_hook_id']);`,
                    // @formatter:on
                },
                {
                    No: 6535,
                    Id: 'E19',
                    TestName: 'Another address is refused, and told which one came',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    Headers: {
                        'x-forwarded-for': '198.51.100.4',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('The request came from IP : 198.51.100.4');`,
                    // @formatter:on
                },
                {
                    No: 6536,
                    Id: 'E20',
                    TestName: 'Another address does not read how a run goes either',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook/status',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                    },
                    Headers: {
                        'x-forwarded-for': '198.51.100.4',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('You are not allowed to call this engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6537,
                    Id: 'E21',
                    TestName: 'The address it names passes, with the secret it had',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                    },
                    Headers: {
                        'x-forwarded-for': '203.0.113.9',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Please provide 'version'");`,
                    // @formatter:on
                },
                {
                    No: 6538,
                    Id: 'E22',
                    TestName: 'Switch the webhook off',
                    Url: '/sites/engine-hooks/$id?select=_id',
                    Method: 'PUT',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: false,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; body.user = ST.g.adminUser._id.toString(); finalUrl = finalUrl.replace('$id', this.temp['engine_hook_id']);`,
                    // @formatter:on
                },
                {
                    No: 6539,
                    Id: 'E23',
                    TestName: 'Switched off : every call is refused',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This engine webhook is switched off.');`,
                    // @formatter:on
                },
                {
                    No: 6540,
                    Id: 'E24',
                    TestName: 'The calls for the page : the newest first, refused ones too, with where they came from and never a secret',
                    Url: '/sites/engine-hooks/$admin_path/recent-calls',
                    Body: {
                        hookId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath); body.hookId = this.temp['engine_hook_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).to.be.greaterThan(5); expect(resp.data[0].at).to.be.at.least(resp.data[1].at); expect(resp.data[0].message).eql('This engine webhook is switched off.'); for (const call of resp.data) expect(call.state).eql('REFUSED'); expect(resp.data.map(call => call.message)).to.include('A wrong secret.'); expect(resp.data.map(call => call.caller)).to.include('198.51.100.4'); expect(JSON.stringify(resp.data)).to.not.contain('the secret of the sheet');`,
                    // @formatter:on
                },
                {
                    No: 6541,
                    Id: 'E25',
                    TestName: 'The calls of a webhook which is not there',
                    Url: '/sites/engine-hooks/$admin_path/recent-calls',
                    Body: {
                        hookId: '0123456789abcdef01234567',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This account has no such engine webhook.');`,
                    // @formatter:on
                },
                {
                    No: 6542,
                    Id: 'E26',
                    TestName: 'The calls without a webhook',
                    Url: '/sites/engine-hooks/$admin_path/recent-calls',
                    Body: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'hookId'.");`,
                    // @formatter:on
                },
                {
                    No: 6543,
                    Id: 'E27',
                    TestName: 'A page of another account : the calls of its webhooks',
                    Url: '/sites/engine-hooks/$john_path/recent-calls',
                    Body: {
                        hookId: '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$john_path', ST.g.adminUserJohn.apiPath); body.hookId = this.temp['engine_hook_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('This page belongs to another account : a person of the panel asks for its own account only.');`,
                    // @formatter:on
                },
                 {
                    No: 6544,
                    Id: 'E28',
                    TestName: 'Webhooks are not for a developer : one is added to the account',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ name: 'Sheet Engine Developer', email: 'sheet_engine_dev_' + Date.now() + '@example.com', password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('the password of the developer of the sheet', S.ML.m.GeneralUtils.getCommunicationSecretAM()), user: ST.g.adminUser._id.toString(), userType: 'DEVELOPER', apiPath: 'sheetenginedev' + Date.now() })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['engine_developer'] = resp.data;`,
                    // @formatter:on
                },
                 {
                    No: 6545,
                    Id: 'E29',
                    TestName: 'It signs in',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: '', password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom('the password of the developer of the sheet', S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: ST.accessToken })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.email = this.temp['engine_developer'].email;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['engine_developer_jwt'] = resp.data.accessToken;`,
                    // @formatter:on
                },
              {
                    No: 6546,
                    Id: 'E30',
                    TestName: 'It lists no webhook',
                    Url: '/sites/engine-hooks/query',
                    Body: {
                        find: {},
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['engine_developer_jwt'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Engine webhooks belong to the administrator of the account.');`,
                    // @formatter:on
                },
                {
                    No: 6547,
                    Id: 'E31',
                    TestName: 'It makes no webhook',
                    Url: '/sites/engine-hooks',
                    Body: {
                        name: 'Sheet webhook',
                        hookUrl: 'sheet_engine_hook_3',
                        hookAccessToken: 'sheet_engine_token',
                        allowedIPs: [],
                        allowDowngrade: false,
                        active: true,
                        user: '',
                        hookSecret: 'the secret of the sheet',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['engine_developer_jwt']; body.user = this.temp['engine_developer']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Engine webhooks belong to the administrator of the account.');`,
                    // @formatter:on
                },
                {
                    No: 6548,
                    Id: 'E32',
                    TestName: 'It reads no call',
                    Url: '/sites/engine-hooks/$path/recent-calls',
                    Body: {
                        hookId: '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['engine_developer_jwt']; finalUrl = finalUrl.replace('$path', this.temp['engine_developer'].apiPath); body.hookId = this.temp['engine_hook_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Engine webhooks belong to the administrator of the account.');`,
                    // @formatter:on
                },
                {
                    No: 6549,
                    Id: 'E33',
                    TestName: 'Remove the developer',
                    Url: '/sites/users/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['engine_developer']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['engine_developer']; delete this.temp['engine_developer_jwt'];`,
                    // @formatter:on
                },
                {
                    No: 6550,
                    Id: 'E34',
                    TestName: 'Clear the calls',
                    Url: '/sites/engine-hooks/$admin_path/clear-recent-calls',
                    Body: {
                        hookId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath); body.hookId = this.temp['engine_hook_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6551,
                    Id: 'E35',
                    TestName: 'No call is left',
                    Url: '/sites/engine-hooks/$admin_path/recent-calls',
                    Body: {
                        hookId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath); body.hookId = this.temp['engine_hook_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6552,
                    Id: 'E36',
                    TestName: 'Remove the webhook',
                    Url: '/sites/engine-hooks/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.AuthorizationOfRow = this.temp['admin_jwt']; finalUrl = finalUrl.replace('$id', this.temp['engine_hook_id']);`,
                    // @formatter:on
                },
                {
                    No: 6553,
                    Id: 'E37',
                    TestName: 'A webhook removed answers as one which never was',
                    Url: '/sites/engine-update/$admin_path/sheet_engine_hook',
                    Body: {
                        token: 'sheet_engine_token',
                        secret: 'the secret of the sheet',
                        version: 'latest',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Invalid credentials provided for the engine webhook.');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['engine_hook_id'];`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
