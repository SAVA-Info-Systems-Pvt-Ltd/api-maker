import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'CUSTOM APIS',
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
                    No: 1015,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1155']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tc");
                        expect(resp.data.name).eql("tc");
                    `,
                    // @formatter:on
                },
                {
                    No: 1016,
                    Id: '2',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/tc',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("world");`,
                    // @formatter:on
                },
                {
                    No: 1017,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Save new custom API for Save function',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tcas");
                        expect(resp.data.name).eql("test_custom_apis");
                    `,
                    // @formatter:on
                },
                {
                    No: 1018,
                    Id: '4',
                    TestName: 'Use above SAVE function api',
                    Url: '/custom-api/$admin_path/tcas',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.dbopt1.first_name).eql("Bhv4ewhs");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 1019,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Save custom api as GetbyId api',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1028']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tcg");
                        expect(resp.data.name).eql("test_custom_getbyid");
                    `,
                    // @formatter:on
                },
                {
                    No: 1020,
                    Id: '6',
                    TestName: 'Use above GetById function api',
                    Url: '/custom-api/$admin_path/tcg',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dbopt.customer_id).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1021,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Save custom api as GetAll api',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tcga");
                        expect(resp.data.name).eql("tc_getAll");
                    `,
                    // @formatter:on
                },
                {
                    No: 1022,
                    Id: '8',
                    TestName: 'Use above GetAll function api',
                    Url: '/custom-api/$admin_path/tcga',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dbopt.length).eql(11);`,
                    // @formatter:on
                },
                {
                    No: 1023,
                    Id: '9',
                    TestName: 'Save code to test x-am-sandbox-timeout',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tc9");
                        expect(resp.data.name).eql("test_custom_9");
                    `,
                    // @formatter:on
                },
                {
                    No: 1024,
                    Id: '10',
                    TestName: 'Sandbox timeout header test above',
                    Url: '/custom-api/$admin_path/tc9',
                    Headers: {
                        'x-am-sandbox-timeout': 500,
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain("API didn't respond in 500ms.");`,
                    // @formatter:on
                },
                {
                    No: 1025,
                    Id: '11',
                    Doc: 'Y',
                    TestName: 'Save code to check GEN GetAll API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tc11");
                        expect(resp.data.name).eql("test_custom_11");
                    `,
                    // @formatter:on
                },
                {
                    No: 1026,
                    Id: '12',
                    TestName: 'Test above API for GEN GetAll',
                    Url: '/custom-api/$admin_path/tc11',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getgen.length>0).true;`,
                    // @formatter:on
                },
                {
                    TestName: '13,14,15 tests for getToken method check',
                },
                {
                    No: 1027,
                    Id: '13',
                    Doc: 'Y',
                    TestName: 'Save custom api to use getToken method in saveSingleOrMultiple',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1040']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/token");
                        expect(resp.data.name).eql("token");
                    `,
                    // @formatter:on
                },
                {
                    No: 1028,
                    Id: '14',
                    TestName: 'Test above API',
                    Url: '/custom-api/$admin_path/token',
                    Body: {},
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dbcall.first_name).eql('BOB Marley');`,
                    // @formatter:on
                },
                {
                    No: 1029,
                    Id: '15',
                    TestName: 'Delete above saved customer',
                    Url: '/schema/$admin_path/mysql_8/inventory/customers/2345',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: '16,17,18,19,20,21,22 tests for ticket 210',
                },
                {
                    No: 1030,
                    Id: '16',
                    TestName: 'Save custom API to check resetCacheDB method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1041']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/reset_cache");
                        expect(resp.data.name).eql("reset_cache");
                    `,
                    // @formatter:on
                },
                {
                    No: 1031,
                    Id: '17',
                    TestName: 'Save instance-api-settings Not required now, we already saved intance-api-settings in the GET_ALL > 31, so now we need to update only as below',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).true;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_api_id_17'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1032,
                    Id: '18',
                    TestName: 'Set Instance-api-setting enableCaching true',
                    Url: '/sites/instance-api-settings/$api_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1056']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$api_id', this.temp['instance_api_id_17']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['instance_api_id_17']);`,
                    // @formatter:on
                },
                {
                    No: 1033,
                    Id: '19',
                    TestName: 'Get all customers to add new redis key',
                    Url: '/schema/$admin_path/mysql_8/inventory/customers',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1034,
                    Id: '20',
                    TestName: 'Set System API enableCaching true',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1237']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).true;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_api_id_20'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1035,
                    Id: '21A',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = {
                           "find": {
                            "user": ST.g.adminUser._id,
                            "active": true
                          }
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if (item.name === "S3 Service") this.temp['secret-21'] = item;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1036,
                    Id: '21B',
                    TestName: 'Hit \'Get Encrypt data\' api to set cache',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1037,
                    Id: '22',
                    TestName: 'Call 16 number custom api to reset db-api cache of customers table',
                    Url: '/custom-api/$admin_path/reset_cache',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.dbCachereset).eql(2);
                        expect(resp.data.customApiReset).eql(2);
                        expect(resp.data.systemApiReset).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 1038,
                    Id: '22A',
                    TestName: 'Delete above instance-api-settings',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['instance_api_id_17'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['instance_api_id_17']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_api_id_17'];`,
                    // @formatter:on
                },
                {
                    No: 1039,
                    Id: '20A',
                    TestName: 'Delete 20 number ENCRYPT_DATA',
                    Url: '/sites/system-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['instance_api_id_20'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['instance_api_id_20']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_api_id_20'];`,
                    // @formatter:on
                },
                {
                    TestName: '23,24 tests for ticket 237',
                },
                {
                    No: 1040,
                    Id: '23',
                    TestName: 'Call external api from custom api',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1042']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        let myUrl = this.getUrlForCustomAPI('/tc');
                        myUrl = myUrl.replace('127.0.0.1', 'host.docker.internal');
                        body.functionCode = body.functionCode.replace('$url_here', myUrl);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/external");
                        expect(resp.data.name).eql("external");
                    `,
                    // @formatter:on
                },
                {
                    No: 1041,
                    Id: '24',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/external',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.respp.body.data.hello).eql('world');`,
                    // @formatter:on
                },
                {
                    No: 1042,
                    Id: '25',
                    Doc: 'Y',
                    TestName: 'Multiple external api call from custom api',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/multi");
                        expect(resp.data.name).eql("multi");
                    `,
                    // @formatter:on
                },
                {
                    No: 1043,
                    Id: '26',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/multi',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.multiExternal.length).eql(2);
                        for (let answer of resp.data.multiExternal) expect(answer.body.ping).eql('pong');
                    `,
                    // @formatter:on
                },
                {
                    TestName: '27,28,29,30,31,32 tests for ticket 149',
                },
                {
                    No: 1044,
                    Id: '27',
                    Doc: 'Y',
                    TestName: 'Save Custom api for set,get redis key',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1047']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/redisTest");
                        expect(resp.data.name).eql("redisTest");
                    `,
                    // @formatter:on
                },
                {
                    No: 1045,
                    Id: '28',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/redisTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.redis).eql('Bhavesh');`,
                    // @formatter:on
                },
                {
                    No: 1046,
                    Id: '27A',
                    Doc: 'Y',
                    TestName: 'TTL in Array',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1201']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/getSetTtlRedisKeyInArray");
                        expect(resp.data.name).eql("getSetTtlRedisKeyInArray");
                    `,
                    // @formatter:on
                },
                {
                    No: 1047,
                    Id: '28A',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/getSetTtlRedisKeyInArray',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getRedis).eql(null);
                        expect(resp.data.getRedisArray[0]).eql(null);
                        expect(resp.data.getRedisArray[1]).eql(null);
                        expect(resp.data.getRedisArray[2]).eql("75");
                    `,
                    // @formatter:on
                },
                {
                    No: 1048,
                    Id: '29',
                    Doc: 'T',
                    TestName: 'Save Custom api for test TTL in setKey method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/redisTTL");
                        expect(resp.data.name).eql("redisTTL");
                    `,
                    // @formatter:on
                },
                {
                    No: 1049,
                    Id: '30',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/redisTTL',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.redis).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1050,
                    Id: '31',
                    Doc: 'Y',
                    TestName: 'Save Custom api for test removeKey method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/removeKey");
                        expect(resp.data.name).eql("removeKey");
                    `,
                    // @formatter:on
                },
                {
                    No: 1051,
                    Id: '32',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/removeKey',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.removeKey).true;`,
                    // @formatter:on
                },
                {
                    TestName: '33,34,35,36 tests for ticket 250',
                },
                {
                    No: 1052,
                    Id: '33',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.system.utils.db.executeQuery',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1055']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/queryExecute");
                        expect(resp.data.name).eql("queryExecute");
                    `,
                    // @formatter:on
                },
                {
                    No: 1053,
                    Id: '34',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/queryExecute',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.myquery.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 1054,
                    Id: '35',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.system.utils.db.getTableMeta',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1057']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/tableMeta");
                        expect(resp.data.name).eql("tableMeta");
                    `,
                    // @formatter:on
                },
                {
                    No: 1055,
                    Id: '36',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/tableMeta',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.myquery.length).gt(0);`,
                    // @formatter:on
                },
                {
                    TestName: '37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63,64 tests for ticket 299',
                },
                {
                    No: 1056,
                    Id: '37',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.aggregate',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1058']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/aggre");
                        expect(resp.data.name).eql("aggre");
                    `,
                    // @formatter:on
                },
                {
                    No: 1057,
                    Id: '38',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/aggre',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.aggre[0].first_name).eql('JENNIFER');`,
                    // @formatter:on
                },
                {
                    No: 1058,
                    Id: '39',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.distinct',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/dist");
                        expect(resp.data.name).eql("dist");
                    `,
                    // @formatter:on
                },
                {
                    No: 1059,
                    Id: '40',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/dist',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let i = 0; i < ((resp.data.distValue.length) - 1); i++) {
                          if (resp.data.distValue[i].pincode < resp.data.distValue[i+1].pincode) expect().false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1060,
                    Id: '43',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.getAllByStream',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/getAllByStreamMethod");
                        expect(resp.data.name).eql("getAllByStreamMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1061,
                    Id: '44',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/getAllByStreamMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.arr.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 1062,
                    Id: '45',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.getById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/getByIdMethod");
                        expect(resp.data.name).eql("getByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1063,
                    Id: '46',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/getByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.pincode).eql(100050);`,
                    // @formatter:on
                },
                {
                    No: 1064,
                    Id: '47',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.query',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/queryMethod");
                        expect(resp.data.name).eql("queryMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1065,
                    Id: '48',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/queryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getValue[0].pincode).eql(100050);
                        expect(resp.data.getValue[0].customer_id).to.have.key('id', 'name', 'owner_id' );
                    `,
                    // @formatter:on
                },
                {
                    No: 1066,
                    Id: '49',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.saveSingleOrMultiple',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/saveSingleOrMultipleMethod");
                        expect(resp.data.name).eql("saveSingleOrMultipleMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1067,
                    Id: '50',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/saveSingleOrMultipleMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dbcall.first_name).eql('INK');`,
                    // @formatter:on
                },
                {
                    No: 1068,
                    Id: '51',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.removeById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/removeByIdMethod");
                        expect(resp.data.name).eql("removeByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1069,
                    Id: '52',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/removeByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.customer_id).eql(9876);`,
                    // @formatter:on
                },
                {
                    No: 1070,
                    Id: '53',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.masterSave',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1067']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/masterSaveMethod");
                        expect(resp.data.name).eql("masterSaveMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1071,
                    Id: '54',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/masterSaveMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.customer_id).eql(565);`,
                    // @formatter:on
                },
                {
                    No: 1072,
                    Id: '55',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.removeByQuery',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1068']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/removeByQueryMethod");
                        expect(resp.data.name).eql("removeByQueryMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1073,
                    Id: '56',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/removeByQueryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.deletedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1074,
                    Id: '57',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.updateById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/updateByIdMethod");
                        expect(resp.data.name).eql("updateByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1075,
                    Id: '58',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/updateByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addValue.city_name).eql('AHMEDABAD');
                        expect(resp.data.updateValue.city_name).eql('JAMESNAGAR');
                        expect(resp.data.getBy.city_name).eql('JAMESNAGAR');
                        expect(resp.data.removeAbove.city_name).eql('JAMESNAGAR');
                        expect(resp.data.getDel).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 1076,
                    Id: '59',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.queryByStream',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/queryByStreamMethod");
                        expect(resp.data.name).eql("queryByStreamMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1077,
                    Id: '60',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/queryByStreamMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.arr.forEach((res) => {
                          if (res.pincode !== 100050 ) expect().false;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 1078,
                    Id: '61',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.updateMany',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/updateManyMethod");
                        expect(resp.data.name).eql("updateManyMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1079,
                    Id: '62',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/updateManyMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addValue.length).gt(0);
                        expect(resp.data.updateValue.updatedRowsCount).eql(2);
                        expect(resp.data.removeAbove.deletedRowsCount).eql(2);
                        expect(resp.data.getDel.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 1080,
                    Id: '63',
                    Doc: 'Y',
                    TestName: 'Save Custom API sys.db.schema.replaceById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/replaceByIdMethod");
                        expect(resp.data.name).eql("replaceByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1081,
                    Id: '64',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/replaceByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addValue.customer_id).eql(5588);
                        expect(resp.data.replaceValue.first_name).eql('XYZ');
                        expect(resp.data.replaceValue.pincode).eql(123456);
                        expect(resp.data.removeAbove.customer_id).eql(5588);
                        expect(resp.data.getDel.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '65,66,67 tests for ticket 247',
                },
                {
                    No: 1082,
                    Id: '65',
                    Doc: 'NA',
                    TestName: 'Save Custom API for timeout',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1087']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/ct2");
                        expect(resp.data.name).eql("ct2");
                    `,
                    // @formatter:on
                },
                {
                    No: 1083,
                    Id: '66',
                    Doc: 'Y',
                    TestName: 'Save Custom API for callExternalApi method array support',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        let myUrl = this.getUrlForCustomAPI('/ct2');
                        myUrl = myUrl.replace('127.0.0.1', 'host.docker.internal');
                        body.functionCode = body.functionCode.replace('$url_here1', myUrl);
                        body.functionCode = body.functionCode.replace('$url_here2', myUrl);
                        body.functionCode = body.functionCode.replace('$url_here3', myUrl);
                        body.functionCode = body.functionCode.replace('$url_here4', myUrl);
                        body.functionCode = body.functionCode.replace('$url_here5', myUrl);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/etas");
                        expect(resp.data.name).eql("etas");
                    `,
                    // @formatter:on
                },
                {
                    No: 1084,
                    Id: '67',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/etas',
                    Headers: {
                        'x-am-meta': true,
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
                        let seconds = (resp.meta.executionTime).slice(0,-1);
                        expect(parseInt(seconds)).eql(4);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '68,69 tests for ticket 309',
                },
                {
                    No: 1085,
                    Id: '68',
                    TestName: 'Save Custom API for req.body method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1095']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/reqBodyMethod");
                        expect(resp.data.name).eql("reqBodyMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1086,
                    Id: '69',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/reqBodyMethod',
                    Body: {
                        collectionName: 'products',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.responseValue.length).gt(0);`,
                    // @formatter:on
                },
                {
                    TestName: '70,71 tests for ticket 309',
                },
                {
                    No: 1087,
                    Id: '70',
                    TestName: 'Save Custom API for req.query method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1096']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/reqQueryMethod");
                        expect(resp.data.name).eql("reqQueryMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1088,
                    Id: '71',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/reqQueryMethod',
                    QueryParams: {
                        price: 80000,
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
                        resp.data.responseValue.forEach((res) => {
                          expect(res.price).gt(8000);
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '72,73 tests for ticket 23 and 375',
                },
                {
                    No: 1089,
                    Id: '72',
                    Doc: 'Y',
                    TestName: 'Save Custom API for detect changes in databases',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1121']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("databaseChangeDetection");`,
                    // @formatter:on
                },
                {
                    No: 1090,
                    Id: '73',
                    TestName: 'Use above api : the change of a schema is seen on MySQL and MariaDB',
                    Url: '/custom-api/$admin_path/databaseChangeDetection',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.mysql_8CheckForChanges.body.data[0].forEach((res) => {
                            if (res.name === 'customers') expect(res.isChangeHappenedInTable).true;
                        });
                        resp.data.localhost_mariadbCheckForChanges.body.data[0].forEach((res) => {
                            if (res.name === 'customers') expect(res.isChangeHappenedInTable).true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '74,75 tests for ticket 300',
                },
                {
                    No: 1091,
                    Id: '74',
                    Doc: 'Y',
                    TestName: 'Nested Find support in removeByQuery',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1123']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('removeByQueryNestedFind');`,
                    // @formatter:on
                },
                {
                    No: 1092,
                    Id: '75',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/removeByQueryNestedFind',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.resp.deletedRows[0].id).eql(151);`,
                    // @formatter:on
                },
                {
                    TestName: '76,77 tests for ticket 297',
                },
                {
                    No: 1093,
                    Id: '76',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.arrayOperations method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1124']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('arrayOperationsMethod');`,
                    // @formatter:on
                },
                {
                    No: 1094,
                    Id: '77',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/arrayOperationsMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.pushTest[0].forEach((op) => {
                          expect(op.attributes.color).to.include("YELLOW");
                          expect(op.attributes.color).to.include("SKY_BLUE");
                        });
                        resp.data.pullTest[0].forEach((op) => {
                          expect(op.attributes.color).to.not.include("YELLOW");
                          expect(op.attributes.color).to.not.include("SKY_BLUE");
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '78,79,80,81 tests for ticket 299 & 298',
                },
                {
                    No: 1095,
                    Id: '78',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.count method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1125']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('countMethod');`,
                    // @formatter:on
                },
                {
                    No: 1096,
                    Id: '79',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/countMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue).gt(1);`,
                    // @formatter:on
                },
                {
                    No: 1097,
                    Id: '80',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.distinctQuery method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1126']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('distinctQueryMethod');`,
                    // @formatter:on
                },
                {
                    No: 1098,
                    Id: '81',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/distinctQueryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue[0].category_id).eql(56572);`,
                    // @formatter:on
                },
                {
                    TestName: '82,83,84,85,86,87,88,89,90,91,92,93 tests for ticket 123',
                },
                {
                    No: 1099,
                    Id: '82',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.queryByStream and sys.db.schema.getAllByStream methods details examine for MYSQL db',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1134']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('streamApisDetailExamineMysql');`,
                    // @formatter:on
                },
                {
                    No: 1100,
                    Id: '83',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/streamApisDetailExamineMysql',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryStream.length).eql(2);
                        expect(resp.data.queryStream[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.queryStream[0].id).eql(402);
                        expect(resp.data.queryStream[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepString.length).eql(2);
                        expect(resp.data.getAllStreamDeepString[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepString[0].id).eql(402);
                        expect(resp.data.getAllStreamDeepString[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepStringiFy.length).eql(2);
                        expect(resp.data.getAllStreamDeepStringiFy[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepStringiFy[0].id).eql(401);
                        expect(resp.data.getAllStreamDeepStringiFy[1].id).eql(402);
                        expect(resp.data.getAllStreamDeepStringiFy[0].status).eql(0);
                        expect(resp.data.getAllStreamDeepStringiFy[1].status).eql(1);

                        expect(resp.data.deleted.deletedRowsCount).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 1101,
                    Id: '84',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.queryByStream and sys.db.schema.getAllByStream methods details examine for MONGO db',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1135']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('streamApisDetailExamineMongo');`,
                    // @formatter:on
                },
                {
                    No: 1102,
                    Id: '85',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/streamApisDetailExamineMongo',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryStream.length).eql(2);
                        expect(resp.data.queryStream[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.queryStream[0].id).eql(402);
                        expect(resp.data.queryStream[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepString.length).eql(2);
                        expect(resp.data.getAllStreamDeepString[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepString[0].id).eql(402);
                        expect(resp.data.getAllStreamDeepString[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepStringiFy.length).eql(2);
                        expect(resp.data.getAllStreamDeepStringiFy[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepStringiFy[0].id).eql(401);
                        expect(resp.data.getAllStreamDeepStringiFy[1].id).eql(402);
                        expect(resp.data.getAllStreamDeepStringiFy[0].status).eql(false);
                        expect(resp.data.getAllStreamDeepStringiFy[1].status).eql(true);

                        expect(resp.data.deleted.deletedRowsCount).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 1105,
                    Id: '88',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.queryByStream and sys.db.schema.getAllByStream methods details examine for POSTGRESQL',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1137']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('streamApisDetailExaminePostgresql');`,
                    // @formatter:on
                },
                {
                    No: 1106,
                    Id: '89',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/streamApisDetailExaminePostgresql',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryStream.length).eql(2);
                        expect(resp.data.queryStream[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.queryStream[0].id).eql(402);
                        expect(resp.data.queryStream[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepString.length).eql(2);
                        expect(resp.data.getAllStreamDeepString[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepString[0].id).eql(402);
                        expect(resp.data.getAllStreamDeepString[1].id).eql(403);

                        expect(resp.data.getAllStreamDeepStringiFy.length).eql(2);
                        expect(resp.data.getAllStreamDeepStringiFy[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepStringiFy[0].id).eql(401);
                        expect(resp.data.getAllStreamDeepStringiFy[1].id).eql(402);
                        expect(resp.data.getAllStreamDeepStringiFy[0].status).eql(0);
                        expect(resp.data.getAllStreamDeepStringiFy[1].status).eql(1);

                        expect(resp.data.deleted.deletedRowsCount).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 1107,
                    Id: '90',
                    Doc: 'Y',
                    TestName: 'sys.db.schema.queryByStream and sys.db.schema.getAllByStream methods details examine for MARIADB',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1138']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('streamApisDetailExamineMariadb');`,
                    // @formatter:on
                },
                {
                    No: 1108,
                    Id: '91',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/streamApisDetailExamineMariadb',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryStream.length).eql(2);
                        expect(resp.data.queryStream[0].owner_id.first_name).eql('JOHNNY');

                        expect(resp.data.getAllStreamDeepString.length).eql(2);
                        expect(resp.data.getAllStreamDeepString[0].owner_id.first_name).eql('JOHNNY');

                        expect(resp.data.getAllStreamDeepStringiFy.length).eql(2);
                        expect(resp.data.getAllStreamDeepStringiFy[0].owner_id.first_name).eql('JOHNNY');
                        expect(resp.data.getAllStreamDeepStringiFy[0].status).eql(0);
                        expect(resp.data.getAllStreamDeepStringiFy[1].status).eql(1);

                        expect(resp.data.deleted.deletedRowsCount).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '94 to 123 tests for ticket 336',
                },
                {
                    No: 1111,
                    Id: '94',
                    TestName: 'Change content type to HTML in response',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1156']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeHtml');`,
                    // @formatter:on
                },
                {
                    No: 1112,
                    Id: '95',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeHtml',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).contains("<html>");
                        expect(respHeaders['content-type']).eql('text/html');
                    `,
                    // @formatter:on
                },
                {
                    No: 1113,
                    Id: '96',
                    TestName: 'Change content type to HTML and set object as return',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1157']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeHtmlWithObject');`,
                    // @formatter:on
                },
                {
                    No: 1114,
                    Id: '97',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeHtmlWithObject',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.hello).eql('world');`,
                    // @formatter:on
                },
                {
                    No: 1115,
                    Id: '98',
                    TestName: 'Change content type to HTML and set response error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1158']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeHtmlWithErrorMessage');`,
                    // @formatter:on
                },
                {
                    No: 1116,
                    Id: '99',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeHtmlWithErrorMessage',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).contains('<html>');
                        expect(resp.errors[0].message).eql('error message');
                    `,
                    // @formatter:on
                },
                {
                    No: 1117,
                    Id: '100',
                    TestName: 'Change content type to TEXT',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1159']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeText');`,
                    // @formatter:on
                },
                {
                    No: 1118,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeText',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).eql('Hello world here very long text.');`,
                    // @formatter:on
                },
                {
                    No: 1119,
                    Id: '102',
                    TestName: 'Change content type to TEXT and set response error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1160']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeTextWithError');`,
                    // @formatter:on
                },
                {
                    No: 1120,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeTextWithError',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('Hello world here very long text.');
                        expect(resp.errors[0].message).eql('error message');
                    `,
                    // @formatter:on
                },
                {
                    No: 1121,
                    Id: '104',
                    TestName: 'Change content type to TEXT and set object as return',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1161']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeTextWithObject');`,
                    // @formatter:on
                },
                {
                    No: 1122,
                    Id: '105',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeTextWithObject',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hello).eql('world');
                        expect(resp.errors[0].message).eql('error message');
                    `,
                    // @formatter:on
                },
                {
                    No: 1123,
                    Id: '106',
                    TestName: 'Change content type to YAML',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1162']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeYaml');`,
                    // @formatter:on
                },
                {
                    No: 1124,
                    Id: '107',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeYaml',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains("hello: world");`,
                    // @formatter:on
                },
                {
                    No: 1125,
                    Id: '108',
                    TestName: 'Change content type to XML',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1163']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('contentTypeXml');`,
                    // @formatter:on
                },
                {
                    No: 1126,
                    Id: '109',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/contentTypeXml',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).contains("<statusCode>400</statusCode>");
                        expect(resp).contains("<hello>world</hello>");
                        expect(resp).contains("<code>400</code>");
                        expect(resp).contains("<success>false</success>");
                        expect(resp).contains("<message>Error message here.</message>");
                    `,
                    // @formatter:on
                },
                {
                    No: 1127,
                    Id: '110',
                    TestName: 'Change status code Bad_request',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1164']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeBadRequest');`,
                    // @formatter:on
                },
                {
                    No: 1128,
                    Id: '111',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeBadRequest',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1129,
                    Id: '112',
                    TestName: 'Change status code Created',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1165']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeCreated');`,
                    // @formatter:on
                },
                {
                    No: 1130,
                    Id: '113',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeCreated',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1131,
                    Id: '114',
                    TestName: 'Change status code Forbidden',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1166']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeForbidden');`,
                    // @formatter:on
                },
                {
                    No: 1132,
                    Id: '115',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeForbidden',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1133,
                    Id: '116',
                    TestName: 'Change status code OK',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1167']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeOk');`,
                    // @formatter:on
                },
                {
                    No: 1134,
                    Id: '117',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeOk',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1135,
                    Id: '118',
                    TestName: 'Change status code RESOURCE_NOT_FOUND',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1168']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeResourceNotFound');`,
                    // @formatter:on
                },
                {
                    No: 1136,
                    Id: '119',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeResourceNotFound',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1137,
                    Id: '120',
                    TestName: 'Change status code Unauthorized',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1169']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeUnauthorized');`,
                    // @formatter:on
                },
                {
                    No: 1138,
                    Id: '121',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeUnauthorized',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1139,
                    Id: '122',
                    TestName: 'Change status code NO_CONTENT',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1188']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeNoContent');`,
                    // @formatter:on
                },
                {
                    No: 6483,
                    Id: '122x',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeNoContent',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.httpStatus).eql(200); /* Nothing was returned : the status the code named is not written either. */`,
                    // @formatter:on
                },
                {
                    TestName: '124,125 tests for ticket 338',
                },
                {
                    No: 1140,
                    Id: '124',
                    Doc: 'NA',
                    TestName: 'error still logs are there',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1189']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('errorLogTest');`,
                    // @formatter:on
                },
                {
                    No: 1141,
                    Id: '125',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/errorLogTest',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).match(/Cannot read properties of null \\(reading 'toString'\\)|null is not an object \\(evaluating '.*toString'\\)/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                        expect(resp.errors[0].stack[1]).contains("MainSandbox.ts:5");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1142,
                    Id: '125A',
                    TestName: 'Get above API logs',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('logs here');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '126,127,128,129,130 tests for ticket 253',
                },
                {
                    No: 1143,
                    Id: '126',
                    TestName: 'apiAccessType: IS_PUBLIC of countries',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1190']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiAccessType).eql('IS_PUBLIC');`,
                    // @formatter:on
                },
                {
                    No: 1144,
                    Id: '127',
                    TestName: 'apiAccessType: IS_PUBLIC of states',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1191']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiAccessType).eql('IS_PUBLIC');`,
                    // @formatter:on
                },
                {
                    No: 1145,
                    Id: '128',
                    TestName: 'apiAccessType: IS_PUBLIC of cities',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1192']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiAccessType).eql('IS_PUBLIC');`,
                    // @formatter:on
                },
                {
                    No: 1146,
                    Id: '129',
                    TestName: 'Override support in callExternalApi method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1193']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('overridesCallExternalApi');`,
                    // @formatter:on
                },
                {
                    No: 1147,
                    Id: '130',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/overridesCallExternalApi',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.allData[2][0].body.data.city_name).eql("Vittis");
                        expect(resp.data.allData[2][1].body.data.state_name).eql("Oulu");
                        expect(resp.data.allData[2][2].body.data.country_name).eql("FINLAND");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '131 to 135 tests for ticket 334',
                },
                {
                    No: 1148,
                    Id: '131',
                    TestName: 'Set Status code 555 and set error code 401 and get both in response',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1198']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('statusCodeAndErrorCode');`,
                    // @formatter:on
                },
                {
                    No: 1149,
                    Id: '132',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/statusCodeAndErrorCode',
                    StatusCode: 555,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.statusCode).eql(401);
                        expect(resp.data).eql('World');
                        expect(resp.errors[0].code).eql(401);
                        expect(resp.errors[0].message).eql('This is error');
                    `,
                    // @formatter:on
                },
                {
                    No: 1150,
                    Id: '133',
                    TestName: 'Set Prehook with Status code 555 and set error code 401 and get both in response',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1199']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks[0].name).eql('statusCode');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['system-api-setting-133'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1151,
                    Id: '134',
                    Doc: 'Y',
                    TestName: 'Get secret keys',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'name',
                        ],
                    },
                    StatusCode: 555,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.statusCode).eql(401);
                        expect(resp.success).eql(false);
                        expect(resp.data.hello).eql('world');
                        expect(resp.errors[0].code).eql(401);
                        expect(resp.errors[0].message).eql('This is error');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['common-1'];`,
                    // @formatter:on
                },
                {
                    No: 1152,
                    Id: '135',
                    Doc: 'NA',
                    TestName: 'Delete prehook for above 133',
                    Url: '/sites/system-api-hooks/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1200']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body._id = this.temp['system-api-setting-133'];
                        finalUrl = finalUrl.replace('$admin_path', this.temp['system-api-setting-133']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.key('_id');`,
                    // @formatter:on
                },
                {
                    TestName: '136 to 147 tests for ticket 337',
                },
                {
                    No: 1153,
                    Id: '136',
                    TestName: 'Set Custom API methodType as POST',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1248']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$methodTypeChange', "POST");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "POST_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "POST_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "POST_method");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('POST_method');`,
                    // @formatter:on
                },
                {
                    No: 1154,
                    Id: '137',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/POST_method',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('world');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['requestId'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1155,
                    Id: '138',
                    TestName: 'Get logs for above custom API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['requestId'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('1234');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['requestId'];`,
                    // @formatter:on
                },
                {
                    No: 1156,
                    Id: '139',
                    TestName: 'Set Custom API methodType as GET',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1248']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$methodTypeChange', "GET");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "GET_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "GET_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "GET_method");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('GET_method');`,
                    // @formatter:on
                },
                {
                    No: 1157,
                    Id: '140',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/GET_method',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('world');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['requestId'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1158,
                    Id: '141',
                    TestName: 'Get logs for above custom API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['requestId'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('1234');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['requestId'];`,
                    // @formatter:on
                },
                {
                    No: 1159,
                    Id: '142',
                    TestName: 'Set Custom API methodType as PUT',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1248']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$methodTypeChange', "PUT");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "PUT_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "PUT_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "PUT_method");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('PUT_method');`,
                    // @formatter:on
                },
                {
                    No: 1160,
                    Id: '143',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/PUT_method',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('world');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['requestId'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1161,
                    Id: '144',
                    TestName: 'Get logs for above custom API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['requestId'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('1234');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['requestId'];`,
                    // @formatter:on
                },
                {
                    No: 1162,
                    Id: '145',
                    TestName: 'Set Custom API methodType as DELETE',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1248']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$methodTypeChange', "DELETE");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "DELETE_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "DELETE_method");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "DELETE_method");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('DELETE_method');`,
                    // @formatter:on
                },
                {
                    No: 1163,
                    Id: '146',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/DELETE_method',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('world');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['requestId'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1164,
                    Id: '147',
                    TestName: 'Get logs for above custom API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['requestId'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('1234');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['requestId'];`,
                    // @formatter:on
                },
                {
                    TestName: '148,149,150,151 tests for ticket 365',
                },
                {
                    No: 1165,
                    Id: '148',
                    TestName: 'OctetStream, check writeFile and readFile base64 value is same or not',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('writeReadFileBase64Content');`,
                    // @formatter:on
                },
                {
                    No: 1166,
                    Id: '149',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/writeReadFileBase64Content',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        // The file is sent as it is (application/octet-stream) and "resp" is its UTF-8 reading, so the bytes are downloaded again.
                        expect(respHeaders['content-type']).eql('application/octet-stream');
                        expect(respHeaders['content-disposition']).eql('attachment; filename="small.jpg"');
                        const fileResp = await require('undici').request(finalUrl, { method: 'POST', headers: test.Headers, body: '{}' });
                        const fileBytes = Buffer.from(await fileResp.body.arrayBuffer());
                        expect(fileBytes.toString('base64')).eql("/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAIBAQIBAQICAgICAgICAwUDAwMDAwYEBAMFBwYHBwcGBwcICQsJCAgKCAcHCg0KCgsMDAwMBwkODw0MDgsMDAz/2wBDAQICAgMDAwYDAwYMCAcIDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAz/wAARCAAdABwDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD9/KKK8Z/bU/bh8K/sM+DfD+r+J7O+1FvFOsLomm2ttqOl6b59w0Ms2Dc6nd2lonywthXnDOxVUV2OKTklv/Vw/r7j2aivmb4xf8FUfAXwI8d/C7QfE2g+MdHn+Ko00WEmppYaS9hJfTx28UEtte3UF3PNHJKnnx2UFy1sCGmEaspb6Zq+V25ul2vmt1+IbOz7J/eFeaftRfs0W37UfgAaBdeKfFHhWEmVJ5NIFlcRX9vLE8M1tdWd/bXVjdQOjkFLi3k2nDLtYZr0uis5RUlZjTad0fIS/wDBGX4e6Vp2g6donjH4jeGtD0bTvDunXOl6bLpawaz/AGFqD6hp8lw72LzLtnkkzFbyQ2+1toiXC4+vaKK0cm9H3b+b3f4L5JLZEqKW3kvu0X9fPc//2Q==");
                    `,
                    // @formatter:on
                },
                {
                    No: 1167,
                    Id: '150',
                    TestName: 'OctetStream create new path, add files, zip that file and download',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('writeReadFileBase64ContentWithZipFolder');`,
                    // @formatter:on
                },
                {
                    No: 1168,
                    Id: '151',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/writeReadFileBase64ContentWithZipFolder',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.lengthOf.above(1);`,
                    // @formatter:on
                },
                {
                    TestName: '152,153,154,155 tests for ticket 224',
                },
                {
                    No: 1169,
                    Id: '152',
                    TestName: 'Save API and check active version',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('saveCustomApiVersionTest');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom_api_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1170,
                    Id: '153',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/saveCustomApiVersionTest',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('v3');`,
                    // @formatter:on
                },
                {
                    No: 1171,
                    Id: '154',
                    TestName: 'When we update custom API, the active version must not change',
                    Url: '/sites/functions/$custom_id/replace',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body._id = this.temp['custom_api_id'];
                        finalUrl = finalUrl.replace('$custom_id', this.temp['custom_api_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1172,
                    Id: '155',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/saveCustomApiVersionTest',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('v3');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['custom_api_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'tests for ticket 394',
                },
                {
                    TestName: '158 to 170 tests for ticket 396',
                },
                {
                    No: 1173,
                    Id: '158',
                    Doc: 'Y',
                    TestName: 'encypt decrypt hash check',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('encrypt_decrypt_hash_check');`,
                    // @formatter:on
                },
                {
                    No: 1174,
                    Id: '159',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/encrypt_decrypt_hash_check',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.encryptData.length).gte(1);
                        expect(resp.data.decryptData).eql('BHAVESH');
                        expect(resp.data.hash.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1175,
                    Id: '160',
                    Doc: 'Y',
                    TestName: 'encypt & decrypt All Data Types (obj/arr/string/num/bool)',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3035']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('encryptAndDecryptAllDataTypes');`,
                    // @formatter:on
                },
                {
                    No: 1176,
                    Id: '161',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/encryptAndDecryptAllDataTypes',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.encryptArray.length).gte(1);
                        expect(resp.data.encryptString.length).gte(1);
                        expect(resp.data.encryptObject.length).gte(1);
                        expect(resp.data.encryptNumber.length).gte(1);
                        expect(resp.data.encryptBoolean.length).gte(1);
                        expect(resp.data.decryptArray).eql(['Bhavesh', 'Mayur']);
                        expect(resp.data.decryptString).eql('Bhavesh');
                        expect(resp.data.decryptObject).eql({ hello: 'world' });
                        expect(resp.data.decryptNumber).eql(10);
                        expect(resp.data.decryptBoolean).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 1177,
                    Id: '162',
                    Doc: 'Y',
                    TestName: 'Create hash of All Data Types (obj/arr/string/num/bool)',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3036']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('hashAllDataTypes');`,
                    // @formatter:on
                },
                {
                    No: 1178,
                    Id: '163',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/hashAllDataTypes',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hashArray.length).gte(1);
                        expect(resp.data.hashString.length).gte(1);
                        expect(resp.data.hashObject.length).gte(1);
                        expect(resp.data.hashNumber.length).gte(1);
                        expect(resp.data.hashBoolean.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1179,
                    Id: '164',
                    Doc: 'NA',
                    TestName: 'Encypt negative',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3037']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('encryptNegative');`,
                    // @formatter:on
                },
                {
                    No: 1180,
                    Id: '165',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/encryptNegative',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.encryptEmptyObject.length).gte(1);
                        expect(resp.data.decryptEmptyObject.data).eql({});
                        expect(resp.data.encryptEmptyArray.length).gte(1);
                        expect(resp.data.decryptEmptyArray.data).eql([]);
                        expect(resp.data.encryptEmptyString.length).gte(1);
                        expect(resp.data.decryptEmptyString.data).eql("");
                        expect(resp.data.encryptNull.length).gte(1);
                        expect(resp.data.decryptNull.data).eql(null);
                        expect(resp.data.encryptUndefined.length).gte(1);
                        expect(resp.data.decryptUndefined).eql({});
                        expect(resp.data.encryptNaN.length).gte(1);
                        expect(resp.data.decryptNaN.data).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 1181,
                    Id: '166',
                    Doc: 'Na',
                    TestName: 'Decrypt negative',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3038']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('decryptNegative');`,
                    // @formatter:on
                },
                {
                    No: 1182,
                    Id: '167',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/decryptNegative',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.decryptString[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                        expect(resp.data.decryptNull[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                        expect(resp.data.decryptUndefined[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                        expect(resp.data.decryptNaN[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                        expect(resp.data.decryptEmptyObject[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                        expect(resp.data.decryptEmptyArray[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1183,
                    Id: '168',
                    Doc: 'NA',
                    TestName: 'Hash negative',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('hashNegative');`,
                    // @formatter:on
                },
                {
                    No: 1184,
                    Id: '169',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/hashNegative',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hashString.length).gte(1);
                        expect(resp.data.hashNull.length).gte(1);
                        expect(resp.data.hashUndefined.length).gte(1);
                        expect(resp.data.hashNaN.length).gte(1);
                        expect(resp.data.hashEmptyArray.length).gte(1);
                        expect(resp.data.hashEmptyObject.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1185,
                    Id: '170',
                    Doc: 'NA',
                    TestName: 'It takes the default secret automatically',
                    Url: '/custom-api/$admin_path/hashNegative',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hashString.length).gte(1);
                        expect(resp.data.hashNull.length).gte(1);
                        expect(resp.data.hashUndefined.length).gte(1);
                        expect(resp.data.hashNaN.length).gte(1);
                        expect(resp.data.hashEmptyArray.length).gte(1);
                        expect(resp.data.hashEmptyObject.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '171 to 186 tests for ticket 436',
                },
                {
                    No: 1186,
                    Id: '171',
                    TestName: 'New custom API for create shared values with x-am-run-in-sandbox: 1',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('createSharedValues');`,
                    // @formatter:on
                },
                {
                    No: 1187,
                    Id: '172',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/createSharedValues',
                    Headers: {
                        'x-am-run-in-sandbox': 1,
                        'x-am-meta': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.shared.counter).eql(1);
                        expect(resp.data.shared.item).eql(56);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['port_number'] = item.port;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1188,
                    Id: '173',
                    TestName: 'Set post hook with use of shared values',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4017']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_ins_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1189,
                    Id: '174',
                    TestName: 'Get all customers with x-am-run-in-sandbox: 1 in headers and above posthook',
                    Method: 'get',
                    Headers: {
                        'x-am-run-in-sandbox': 1,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].counter).eql(1);
                        expect(resp.data[0].item).eql(56);
                        for (let item of resp.meta.runBy) {
                            expect(item.port).eql(this.temp['port_number']);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1190,
                    Id: '175',
                    TestName: 'Again Get all customers with x-am-run-in-sandbox: 1 in headers and above posthook',
                    Method: 'get',
                    Headers: {
                        'x-am-run-in-sandbox': 1,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].counter).eql(1);
                        expect(resp.data[0].item).eql(56);
                        for (let item of resp.meta.runBy) {
                            expect(item.port).eql(this.temp['port_number']);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1191,
                    Id: '176',
                    TestName: 'Delete above instance-api-settings',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_ins_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_ins_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['get_all_ins_id'];
                        delete this.temp['port_number'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1192,
                    Id: '177',
                    TestName: 'Set sandboxCount:4',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.settings.sandbox.sandboxCount).eql(4);`,
                    // @formatter:on
                },
                {
                    No: 1193,
                    Id: '178',
                    TestName: 'After set above sandbox count=4, we need to call any custom API minimum 4 times to create multiple sandbox',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('toCreateNewSandbox');`,
                    // @formatter:on
                },
                {
                    No: 1194,
                    Id: '179',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1195,
                    Id: '179A',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1196,
                    Id: '179B',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1197,
                    Id: '179C',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1198,
                    Id: '180',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['post_arr'] = [];
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1199,
                    Id: '180A',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1200,
                    Id: '180B',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1201,
                    Id: '180C',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1202,
                    Id: '180D',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1203,
                    Id: '180E',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.meta.runBy) {
                            if (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1204,
                    Id: '180F',
                    TestName: 'Use above API with x-am-run-in-sandbox:2',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-run-in-sandbox': 2,
                        'x-am-meta': true,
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
                        // this.temp[‘post_arr’] = [];
                        // for (let item of resp.meta.runBy) {
                        //     If (item.publishToRedis === false) this.temp['post_arr'].push(item.port);
                        // }
                        // let unq_arr = _.uniq(this.temp['post_arr']);
                        // expect(unq_arr.length).eql(2);
                        expect(resp.meta.runBy.length).eql(2);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['post_arr'];`,
                    // @formatter:on
                },
                // Store/date-fns third-party-package block (tests 181-186) removed; it fetched the package version from the store server and installed date-fns from the npm registry.
                {
                    TestName: '187 to 190 tests for ticket 432',
                },
                {
                    No: 1205,
                    Id: '187',
                    TestName: 'Create custom API with enableCaching:true. The answer with its meta data is kept apart from the one without : who asks for the meta data gets them, from the cache too',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4023']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("metaNotComeIfItIsNotInCache");`,
                    // @formatter:on
                },
                {
                    No: 1206,
                    Id: '188',
                    TestName: 'Use above API with meta:false',
                    Url: '/custom-api/$admin_path/metaNotComeIfItIsNotInCache',
                    Headers: {
                        'x-am-meta': false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1207,
                    Id: '189',
                    TestName: 'Use above API with meta:true',
                    Url: '/custom-api/$admin_path/metaNotComeIfItIsNotInCache',
                    Headers: {
                        'x-am-meta': true,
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
                        expect(respHeaders['x-am-data-source']).eql('api');
                        expect(resp).to.have.own.property('meta');
                    `,
                    // @formatter:on
                },
                {
                    No: 6658,
                    Id: '189A',
                    TestName: 'Use above API with meta:true again',
                    Url: '/custom-api/$admin_path/metaNotComeIfItIsNotInCache',
                    Headers: {
                        'x-am-meta': true,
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
                        expect(respHeaders['x-am-data-source']).eql('cache');
                        expect(resp).to.have.own.property('meta');
                    `,
                    // @formatter:on
                },
                {
                    No: 1208,
                    Id: '190',
                    TestName: 'Use \'toCreateNewSandbox\' custom API, created on test 178',
                    Url: '/custom-api/$admin_path/toCreateNewSandbox',
                    Headers: {
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.own.property('meta');`,
                    // @formatter:on
                },
                {
                    TestName: '191 to 194 tests for ticket 429',
                },
                {
                    No: 1209,
                    Id: '191',
                    Doc: 'Y',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body = {"find": {"user": ST.g.adminUser._id, "active": true}}`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let isDefaultValue = [];
                        for (let item of resp.data) {
                            isDefaultValue.push(item.isDefault);
                        }
                        expect(isDefaultValue).to.include(true);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if (item.isDefault === true) this.temp['default_secret_id'] = item._id;
                            if (item.isDefault === false) this.temp['un_default_secret_id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1210,
                    Id: '192',
                    TestName: 'Try to delete default secret',
                    Url: '/sites/secrets/$secret_id',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$secret_id', this.temp['default_secret_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Delete operation is not allowed for default secret.");`,
                    // @formatter:on
                },
                {
                    No: 1211,
                    Id: '193',
                    TestName: 'Try to use un-default secret in custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("useUnDefaultSecret");`,
                    // @formatter:on
                },
                {
                    No: 1212,
                    Id: '194',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/useUnDefaultSecret',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.connectionStringMongodb).eql(null);
                        expect(resp.data.connectionStringRedis).eql(null);
                        expect(resp.data.commonSecret.length).gte(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['default_secret_id'];
                        delete this.temp['un_default_secret_id'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '195 to 197 tests for ticket 437 Clone custom API is basically use create new custom API metho so no need to test, we here test only negative test cases',
                },
                {
                    No: 1213,
                    Id: '195',
                    TestName: 'Get limit:1 custom api name',
                    Url: '/sites/functions/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['existing_custom_api_name'] = resp.data[0].name;
                        this.temp['existing_custom_api_path'] = resp.data[0].path;
                    `,
                    // @formatter:on
                },
                {
                    No: 1214,
                    Id: '196',
                    TestName: 'try to clone with same name as above has',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4027']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$name', this.temp['existing_custom_api_name']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide unique [name].');`,
                    // @formatter:on
                },
                {
                    No: 1215,
                    Id: '197',
                    TestName: 'try to clone with same name as above has',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4027']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('$name', 'newCA');
                        body.functionBasicInfo = body.functionBasicInfo.replace('$path', this.temp['existing_custom_api_path']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide unique [path] and [requestMethod].');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['existing_custom_api_name'];
                        delete this.temp['existing_custom_api_path'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '198, 199 for test BODY value of custom API',
                },
                {
                    No: 1216,
                    Id: '198',
                    TestName: 'Test given body in the custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("customAPIBodyValueTest");`,
                    // @formatter:on
                },
                {
                    No: 1217,
                    Id: '199',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/customAPIBodyValueTest',
                    Body: [
                        2,
                    ],
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0]).eql(40);`,
                    // @formatter:on
                },
                {
                    TestName: '200, 201, 202 for ticket 463',
                },
                {
                    No: 1218,
                    Id: '200',
                    TestName: 'Create Custom API with enableCaching:true and in first use we got api and second time we got as cache',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("enableCachingTrue");`,
                    // @formatter:on
                },
                {
                    No: 1219,
                    Id: '201',
                    TestName: 'Use above api and we got \'api\' in response header',
                    Url: '/custom-api/$admin_path/enableCachingTrue',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 1220,
                    Id: '202',
                    TestName: 'Use above api and we got \'api\' in response header',
                    Url: '/custom-api/$admin_path/enableCachingTrue',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql("cache");`,
                    // @formatter:on
                },
                {
                    No: 1221,
                    Id: '203',
                    TestName: 'Create Custom API with all content type',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("contentTypeInCustomApi");`,
                    // @formatter:on
                },
                {
                    No: 1222,
                    Id: '204',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/contentTypeInCustomApi',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]['application/json'].customer_id).eql(8952);
                        expect(resp.data[1]['text/xml']).contains("<customer_id>8952</customer_id>");
                        expect(resp.data[2]['text/yaml']).contains("customer_id: 8952");
                        expect(resp.data[3]['text/plain'].customer_id).eql(8952);
                        expect(resp.data[4]['text/html'].customer_id).eql(8952);
                        expect(resp.data[5]['application/octet-stream'].customer_id).eql(8952);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '205 to 211 for ticket 558',
                },
                {
                    No: 1223,
                    Id: '205',
                    TestName: 'Create custom API with g.logger.log and content-type=application/json',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("contentTypeTest");`,
                    // @formatter:on
                },
                {
                    No: 1224,
                    Id: '206',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/contentTypeTest',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("Result here");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-1'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1225,
                    Id: '207',
                    TestName: 'Get logs of above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-1'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Logs here");`,
                    // @formatter:on
                },
                {
                    No: 1226,
                    Id: '208',
                    TestName: 'Use above api with content-type = text/yaml',
                    Url: '/custom-api/$admin_path/contentTypeTest',
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains("Result here");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-1'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1227,
                    Id: '209',
                    TestName: 'Get logs of above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-1'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Logs here");`,
                    // @formatter:on
                },
                {
                    No: 1228,
                    Id: '210',
                    TestName: 'Use above api content-type = text/xml',
                    Url: '/custom-api/$admin_path/contentTypeTest',
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains("Result here");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-1'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1229,
                    Id: '211',
                    TestName: 'Get logs of above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-1'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Logs here");`,
                    // @formatter:on
                },
                {
                    TestName: '212 to 214 for ticket 542',
                },
                {
                    No: 1230,
                    Id: '212',
                    TestName: 'Add new custom API with errorList',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("errorListTest");`,
                    // @formatter:on
                },
                {
                    TestName: '215 & 216 for ticket 543',
                },
                {
                    No: 1233,
                    Id: '215',
                    TestName: 'Create custom API with "throw string"',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwString");`,
                    // @formatter:on
                },
                {
                    No: 1234,
                    Id: '216',
                    TestName: 'Use above custom api, we will get proper error',
                    Url: '/custom-api/$admin_path/throwString',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Throw string error from custom api.");`,
                    // @formatter:on
                },
                {
                    TestName: '217 to 221 for ticket 535',
                },
                {
                    No: 1235,
                    Id: '217',
                    TestName: 'Save collection setting for mysql_8 > products, with enableCaching=true',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).eql(true);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-217-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1236,
                    Id: '218',
                    TestName: 'Save new custom API with get_all call of mysql_8 > products',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5074']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("instanceAPICachingTest");`,
                    // @formatter:on
                },
                {
                    No: 1237,
                    Id: '219',
                    TestName: 'Use above custom api, We will get data',
                    Url: '/custom-api/$admin_path/instanceAPICachingTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1238,
                    Id: '220',
                    TestName: 'Use above custom api again and We will get proper data',
                    Url: '/custom-api/$admin_path/instanceAPICachingTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1239,
                    Id: '221',
                    TestName: 'Delete above collection setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-217-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '222 to 231 for ticket 572',
                },
                {
                    No: 1240,
                    Id: '222',
                    TestName: 'Save new custom API with return string "Res from Custom API" and Pre hook which will return "ABC"',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.versions[0].preHooks[0].hookCode=body.versions[0].preHooks[0].hookCode.replace("$value","ABC");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookReturn");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['prePostId'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1241,
                    Id: '223',
                    TestName: 'Use above custom api, We will get Pre hook return "ABC"',
                    Url: '/custom-api/$admin_path/prePostHookReturn',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 1242,
                    Id: '224',
                    TestName: 'Update custom API with return Pre hook which will return "null"',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.versions[0].preHooks[0].hookCode=body.versions[0].preHooks[0].hookCode.replace("$value",null);
                        finalUrl = finalUrl + this.temp['prePostId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookReturn");`,
                    // @formatter:on
                },
                {
                    No: 1243,
                    Id: '225',
                    TestName: 'Use above custom api, We will get Pre hook return "null"',
                    Url: '/custom-api/$admin_path/prePostHookReturn',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 1244,
                    Id: '226',
                    TestName: 'Update custom API with return POST hook which will return "ABC"',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.versions[0].postHooks = body.versions[0].preHooks;
                        body.versions[0].preHooks = [];
                        body.versions[0].postHooks[0].hookCode=body.versions[0].postHooks[0].hookCode.replace("$value","ABC");
                        finalUrl = finalUrl + this.temp['prePostId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookReturn");`,
                    // @formatter:on
                },
                {
                    No: 1245,
                    Id: '227',
                    TestName: 'Use above custom api, We will get Pre hook return "ABC"',
                    Url: '/custom-api/$admin_path/prePostHookReturn',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 1246,
                    Id: '228',
                    TestName: 'Update custom API with return POST hook which will return "null"',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.versions[0].postHooks = body.versions[0].preHooks;
                        body.versions[0].preHooks = [];
                        body.versions[0].postHooks[0].hookCode=body.versions[0].postHooks[0].hookCode.replace("$value",null);
                        finalUrl = finalUrl + this.temp['prePostId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookReturn");`,
                    // @formatter:on
                },
                {
                    No: 1247,
                    Id: '229',
                    TestName: 'Use above custom api, We will get POST hook return "null"',
                    Url: '/custom-api/$admin_path/prePostHookReturn',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 1248,
                    Id: '230',
                    TestName: 'Update custom API with return override POST hook which will return "Response from Post"',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.versions[0].postHooks = body.versions[0].preHooks;
                        body.versions[0].postHooks[0].hookCode=body.versions[0].postHooks[0].hookCode.replace("$value","Response from POST");
                        finalUrl = finalUrl + this.temp['prePostId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookReturn");`,
                    // @formatter:on
                },
                {
                    No: 1249,
                    Id: '231',
                    TestName: 'Use above custom api, We will get override value of POST hook return "Response from Post"',
                    Url: '/custom-api/$admin_path/prePostHookReturn',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Response from POST");`,
                    // @formatter:on
                },
                {
                    TestName: '232 to 249 for ticket 538',
                },
                {
                    No: 1250,
                    Id: '232',
                    TestName: 'Get all customers and below get token of any customer',
                    Url: '$url',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("$url", "/schema/test/mongodb/inventory/customers");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['first_name'] = resp.data[0].first_name;
                        this.temp['last_name'] = resp.data[0].last_name;
                    `,
                    // @formatter:on
                },
                {
                    No: 1251,
                    Id: '233',
                    TestName: 'Get token from customers collection',
                    Url: '/system-api/$admin_path/token',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5082']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body[0].u = this.temp['first_name'];
                        body[0].p = this.temp['last_name'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['AM_DB_token_customers'] = resp.data[0].token;`,
                    // @formatter:on
                },
                {
                    No: 1252,
                    Id: '234',
                    TestName: 'Create custom API with',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6007']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = body.customAPI;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookAuth");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['c-234'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1253,
                    Id: '235',
                    TestName: 'Make \'S3 Service\' un-default,',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecret._id);`,
                    // @formatter:on
                },
                {
                    No: 1254,
                    Id: '236',
                    TestName: 'Make \'Two_Secret\' as default secret',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecretTwo._id);`,
                    // @formatter:on
                },
                {
                    No: 1255,
                    Id: '237',
                    TestName: 'Use above custom api, and got error x-am-user-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1256,
                    Id: '238',
                    TestName: 'Use above custom api, and got error x-aws-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1257,
                    Id: '239',
                    TestName: 'Use above custom api, and got error x-google-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1258,
                    Id: '240',
                    TestName: 'Use above custom api, and got error x-azure-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1259,
                    Id: '241',
                    TestName: 'Use above custom api, provide all auth and get response',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                        'x-azure-authorization': 'abcd_6666666666',
                        'x-am-run-in-sandbox': 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHook.authAMUser.name).eql("TestApiUser");
                        expect(!!resp.data.preHook.authAMDB.first_name).eql(true);
                        expect(resp.data.preHook.authAWS).to.eql({});
                        expect(resp.data.preHook.authGoogle).to.eql({});
                        expect(resp.data.preHook.authAzure).to.eql({});

                        expect(resp.data.postHook.authAMUser.name).eql("TestApiUser");
                        expect(!!resp.data.postHook.authAMDB.first_name).eql(true);
                        expect(resp.data.postHook.authAWS).to.eql({});
                        expect(resp.data.postHook.authGoogle).to.eql({});
                        expect(resp.data.postHook.authAzure).to.eql({});
                    `,
                    // @formatter:on
                },
                {
                    No: 1260,
                    Id: '242',
                    TestName: 'Make \'Two_Secret\' un-default,',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecretTwo._id);`,
                    // @formatter:on
                },
                {
                    No: 1261,
                    Id: '243',
                    TestName: 'Make \'S3 Service\' as default secret',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecret._id);`,
                    // @formatter:on
                },
                {
                    No: 1262,
                    Id: '244',
                    TestName: 'Update custom API with, authTokenInfo',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6007']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        let authTokenInfo = body.authTokenInfo;
                        body = body.customAPI;
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo=authTokenInfo;
                        finalUrl = finalUrl + this.temp['c-234'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("prePostHookAuth");`,
                    // @formatter:on
                },
                {
                    No: 1263,
                    Id: '245',
                    TestName: 'Use above custom api, and got error x-am-user-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1264,
                    Id: '246',
                    TestName: 'Use above custom api, and got error x-aws-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1265,
                    Id: '247',
                    TestName: 'Use above custom api, and got error x-google-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1266,
                    Id: '248',
                    TestName: 'Use above custom api, and got error x-azure-authorization',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 1267,
                    Id: '249',
                    TestName: 'Use above custom api, provide all auth and get response',
                    Url: '/custom-api/$admin_path/prePostHookAuth',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                        'x-azure-authorization': 'abcd_6666666666',
                        'x-am-run-in-sandbox': 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHook.authAMUser.name).eql("TestApiUser");
                        expect(!!resp.data.preHook.authAMDB.first_name).eql(true);
                        expect(resp.data.preHook.authAWS).to.eql({});
                        expect(resp.data.preHook.authGoogle).to.eql({});
                        expect(resp.data.preHook.authAzure).to.eql({});

                        expect(resp.data.postHook.authAMUser.name).eql("TestApiUser");
                        expect(!!resp.data.postHook.authAMDB.first_name).eql(true);
                        expect(resp.data.postHook.authAWS).to.eql({});
                        expect(resp.data.postHook.authGoogle).to.eql({});
                        expect(resp.data.postHook.authAzure).to.eql({});
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'for Encrypt/Decrypt and get token As Mayur suggest to write this test case Test cases 232 is required to test below',
                },
                {
                    No: 1268,
                    Id: '250',
                    TestName: 'Encrypt object using system API',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {
                            e: '',
                            p: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data.e = this.temp['first_name'] ;
                        body.data.p = this.temp['last_name'] ;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['enc-250'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1269,
                    Id: '251',
                    TestName: 'Create custom API. We send encrypted object in body. That will decrypt in custom API code and getToken using decrypted data.',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6014']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("getTokenFromEncryptedString");`,
                    // @formatter:on
                },
                {
                    No: 1270,
                    Id: '252',
                    TestName: 'Use above custom api,',
                    Url: '/custom-api/$admin_path/getTokenFromEncryptedString',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = this.temp['enc-250'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.token.length).gte(1);
                        expect(resp.data.refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '253 & 254 For ticket 529',
                },
                {
                    No: 1271,
                    Id: '253',
                    TestName: 'Create custom API with getSecret() use with Pre and Post hook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("getSecretTest");`,
                    // @formatter:on
                },
                {
                    No: 1272,
                    Id: '254',
                    TestName: 'Use above custom api,',
                    Url: '/custom-api/$admin_path/getSecretTest',
                    Headers: {
                        'x-am-run-in-sandbox': 1,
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
                        expect(resp.data.preHook).eql('customers_token');
                        expect(resp.data.postHook).eql('AES');
                        expect(resp.data.output).eql(10);
                        expect(resp.data.other).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '255 to 300 For ticket 517',
                },
                {
                    No: 1273,
                    Id: '255',
                    TestName: 'Create custom API with \'resetCacheOnModificationOf\'',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("automaticCacheReset");`,
                    // @formatter:on
                },
                {
                    No: 1274,
                    Id: '256',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1275,
                    Id: '257',
                    TestName: 'Use above custom api, get response \'CACHE\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 1276,
                    Id: '258',
                    TestName: 'Save new data in "DB:mongodb:inventory:customers"',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 1344352238788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['save-258'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1277,
                    Id: '260',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    TestName: 'From another custom API use save single API and reset the cache of \'automaticCacheReset\' custom API',
                },
                {
                    No: 1278,
                    Id: '261',
                    TestName: 'Create custom API with save new data in "DB:mongodb:inventory:customers"',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6023']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("saveNewDataCustomApi");`,
                    // @formatter:on
                },
                {
                    No: 1279,
                    Id: '262',
                    TestName: 'Use above custom api, get response \'CACHE\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 1280,
                    Id: '263',
                    TestName: 'Use above custom api, and reset cache of \'automaticCacheReset\' custom API',
                    Url: '/custom-api/$admin_path/saveNewDataCustomApi',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['save-263'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1281,
                    Id: '265',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    TestName: 'call Get all API and it will not reset the cache of \'automaticCacheReset\' custom API',
                },
                {
                    No: 1282,
                    Id: '266',
                    TestName: 'Use above custom api, get response \'CACHE\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 1283,
                    Id: '267',
                    TestName: 'Call get all customers and in next call of customer API it will return cache',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1284,
                    Id: '268',
                    TestName: 'Use above custom api, get response \'CACHE\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete above added data and reset the cache of \'automaticCacheReset\' custom API',
                },
                {
                    No: 1285,
                    Id: '269',
                    TestName: 'Delete above added data and reset cache of the \'automaticCacheReset\'',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['save-258'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['save-258']);`,
                    // @formatter:on
                },
                {
                    No: 1286,
                    Id: '270',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1287,
                    Id: '271',
                    TestName: 'Again Delete above added data and reset cache of the \'automaticCacheReset\'',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" +  this.temp['save-263'];`,
                    // @formatter:on
                },
                {
                    No: 1288,
                    Id: '272',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    TestName: 'Use \'sleepTime\' API to reset the cache of \'automaticCacheReset\' custom API',
                },
                {
                    No: 1289,
                    Id: '273',
                    TestName: 'Use above custom api, get response \'CACHE\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 1290,
                    Id: '274',
                    TestName: 'Call sleepTime custom API and reset the cache of custom API \'automaticCacheReset\'',
                    Url: '/custom-api/$admin_path/sleepTime',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1291,
                    Id: '276',
                    TestName: 'Use above custom api, get response \'API\'',
                    Url: '/custom-api/$admin_path/automaticCacheReset',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1292,
                    Id: '285',
                    TestName: 'Save new data in "DB:mongodb:inventory:customers"',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 1344352238788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['save-258'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: '301 to 324 for ticket 565',
                },
                {
                    No: 1293,
                    Id: '301',
                    TestName: 'Create Pre hook with Schema_Get_All call, So it will generate circular dependancy',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5080']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace("$instance", tab.tabSettings.ins);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-301'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1294,
                    Id: '302',
                    TestName: 'Create custom API with get_all code in which above we added preHook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("circularDependencyTest");`,
                    // @formatter:on
                },
                {
                    No: 1295,
                    Id: '303',
                    TestName: 'Use above custom api, get circular dependency error',
                    Url: '/custom-api/$admin_path/circularDependencyTest',
                    StatusCode: 500,
                    Success: 0,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].code).eql(500); expect(resp.errors[0].apiCallSequence[0]).eql('INSTANCES -> test -> mongodb -> inventory -> products -> SCHEMA_GET_ALL'); expect(resp.errors[0].apiCallSequence[1]).eql('INSTANCES -> test -> mongodb -> inventory -> products -> SCHEMA_GET_ALL'); expect(resp.errors[0].message).eql("Duplicate API calls or cycle detected while calling api [INSTANCES -> test -> mongodb -> inventory -> products -> SCHEMA_GET_ALL].");`,
                    // @formatter:on
                },
                {
                    TestName: 'CustomAPI to Event circular dependency',
                },
                {
                    No: 1296,
                    Id: '305',
                    TestName: 'Create event with listener which has call same event so create cuicular dependency',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6030']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventForCircularDependency");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['event-306'] = resp.data.name;`,
                    // @formatter:on
                },
                {
                    No: 1297,
                    Id: '306',
                    TestName: 'Create custom API with call above added event',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6031']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCircularDependencyTest");`,
                    // @formatter:on
                },
                {
                    No: 1298,
                    Id: '307',
                    TestName: 'Use above custom api, get circular dependency error',
                    Url: '/custom-api/$admin_path/eventCircularDependencyTest',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Circular chain found in event emitting. (eventForCircularDependency) ➜ (eventForCircularDependency)");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Event to Instance through custom API circular dependency',
                },
                {
                    No: 1299,
                    Id: '308',
                    TestName: 'Create event with listener which has call get_all API which has prehook circular dependecy',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("entForCircularDependencyInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['event-308'] = resp.data.name;`,
                    // @formatter:on
                },
                {
                    No: 1300,
                    Id: '309',
                    TestName: 'Create custom API with call above added event',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eCDT");`,
                    // @formatter:on
                },
                {
                    No: 1301,
                    Id: '310',
                    TestName: 'Use custom api to call above added event, get circular dependency error',
                    Url: '/custom-api/$admin_path/eCDT',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql("Duplicate API calls or cycle detected while calling api [INSTANCES -> test -> mongodb -> inventory -> products -> SCHEMA_GET_ALL].");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Instance to Event circular dependency',
                },
                {
                    No: 1302,
                    Id: '311',
                    TestName: 'update Pre hook Schema_Get_All, which is call above added event',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        let data = body;
                        body = this.temp['common-301'];
                        body.preHooks = data;
                        finalUrl = finalUrl + this.temp['common-301']._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-310-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1303,
                    Id: '312',
                    TestName: 'Call above Schema_get_all API and get circular dependency error',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Circular chain found in event emitting. (eventForCircularDependency) ➜ (eventForCircularDependency)");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'CustomAPI call circular dependency Event and instance without await',
                },
                {
                    No: 1304,
                    Id: '313',
                    TestName: 'Create custom API with Circular dependency Event and Instance without \'await\'',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6035']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eICDT");`,
                    // @formatter:on
                },
                {
                    No: 1305,
                    Id: '314',
                    TestName: 'Use custom api to call above added event, get success without error.',
                    Url: '/custom-api/$admin_path/eICDT',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.ev).eql({});
                        expect(resp.data.ins).eql({});
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Event to Instance check from logs circular dependency',
                },
                {
                    No: 1306,
                    Id: '315',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6036']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.queryParams.eventNames.push(this.temp['event-308']);
                        body.queryParams.eventNames.push(this.temp['event-306']);
                        body.eventLog[this.temp['event-308']]={'saveResponseInLog':true};
                        body.eventLog[this.temp['event-306']]={'saveResponseInLog':true};
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("all_permission_cd");`,
                    // @formatter:on
                },
                {
                    No: 1307,
                    Id: '316',
                    TestName: 'Use custom api to call above added event, get circular dependency error',
                    Url: '/custom-api/$admin_path/eCDT',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'System to Instance check circular dependency',
                },
                {
                    No: 1308,
                    Id: '319',
                    TestName: 'Add pre hook in Get_token system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6037']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("GET_TOKEN");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-319'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1309,
                    Id: '320',
                    TestName: 'Call above Get_token API and get circular dependency error',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'one',
                        p: 'one',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql("Duplicate API calls or cycle detected while calling api [SYSTEM_APIS -> test -> Emit event : eventForCircularDependency].");
                    `,
                    // @formatter:on
                },
                {
                    No: 1310,
                    Id: '321',
                    TestName: 'delete above Instance API hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-301']._id;`,
                    // @formatter:on
                },
                {
                    No: 1311,
                    Id: '322',
                    TestName: 'delete above system API hook',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-319'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-319']);`,
                    // @formatter:on
                },
                {
                    TestName: 'For loop ma await sathe multiple getall call karo to e chalva joie',
                },
                {
                    No: 1312,
                    Id: '323',
                    TestName: 'Create custom API with multiple Get_all call in loop',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6038']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("forLoopMultipleCall");`,
                    // @formatter:on
                },
                {
                    No: 1313,
                    Id: '324',
                    TestName: 'Use custom api',
                    Url: '/custom-api/$admin_path/forLoopMultipleCall',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(20);`,
                    // @formatter:on
                },
                {
                    TestName: '325 to 326 for ticket 665',
                },
                {
                    No: 1314,
                    Id: '325',
                    TestName: 'Create custom API and below test case we try to change the custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7012']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("changeCustomAPIName");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ca-323'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1315,
                    Id: '326',
                    TestName: 'Try to change above custom APIs name',
                    Url: '/sites/functions/$id/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7012']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$id', this.temp['ca-323']);
                        body.functionBasicInfo = body.functionBasicInfo.replace('changeCustomAPIName', 'anotherName');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['ca-323'];`,
                    // @formatter:on
                },
                {
                    TestName: '327 to 348 for ticket 676',
                },
                {
                    No: 1316,
                    Id: '327',
                    TestName: 'Throw object as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7014']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwObjectError");`,
                    // @formatter:on
                },
                {
                    No: 1317,
                    Id: '328',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwObjectError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql('{"hello":"world"}');
                    `,
                    // @formatter:on
                },
                {
                    No: 1318,
                    Id: '329',
                    TestName: 'Throw array of two objects as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwTwoObjectError");`,
                    // @formatter:on
                },
                {
                    No: 1319,
                    Id: '330',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwTwoObjectError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors).eql([{ hello: 'world' }, { one: 'two' }]);`,
                    // @formatter:on
                },
                {
                    No: 1320,
                    Id: '333',
                    TestName: 'Throw string as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7017']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwStringError");`,
                    // @formatter:on
                },
                {
                    No: 1321,
                    Id: '334',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwStringError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql("['Bhavesh'], 007");
                    `,
                    // @formatter:on
                },
                {
                    No: 1322,
                    Id: '335',
                    TestName: 'Throw boolean as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwBooleanError");`,
                    // @formatter:on
                },
                {
                    No: 1323,
                    Id: '336',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwBooleanError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 1324,
                    Id: '337',
                    TestName: 'Throw NULL as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwNullError");`,
                    // @formatter:on
                },
                {
                    No: 1325,
                    Id: '338',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwNullError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 1326,
                    Id: '339',
                    TestName: 'Throw undefined as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwUndefinedError");`,
                    // @formatter:on
                },
                {
                    No: 1327,
                    Id: '340',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwUndefinedError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql('Error in code.');
                    `,
                    // @formatter:on
                },
                {
                    No: 1328,
                    Id: '341',
                    TestName: 'Throw float number as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwFloatNumberError");`,
                    // @formatter:on
                },
                {
                    No: 1329,
                    Id: '342',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwFloatNumberError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql(11.11);
                    `,
                    // @formatter:on
                },
                {
                    No: 1330,
                    Id: '343',
                    TestName: 'Throw new date as error, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwNewDateError");`,
                    // @formatter:on
                },
                {
                    No: 1331,
                    Id: '344',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwNewDateError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1332,
                    Id: '345',
                    TestName: 'Throw error and check line number, save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7023']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwErrorAndCheckLineNumber");`,
                    // @formatter:on
                },
                {
                    No: 1333,
                    Id: '346',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwErrorAndCheckLineNumber',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].stack[1]).contains('MainSandbox.ts:6');
                    `,
                    // @formatter:on
                },
                {
                    No: 1334,
                    Id: '347',
                    TestName: 'Throw Symbol as an error , save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7024']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("throwSymbolError");`,
                    // @formatter:on
                },
                {
                    No: 1335,
                    Id: '348',
                    TestName: 'Use above API and check the throw error should be there in response',
                    Url: '/custom-api/$admin_path/throwSymbolError',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(500);
                        expect(resp.errors[0].message).eql('Unknown error.');
                    `,
                    // @formatter:on
                },
                {
                    TestName: '349 to 352 for ticket 696',
                },
                {
                    No: 1336,
                    Id: '349',
                    TestName: 'Create new custom API with g.res.contentType = \'image/gif\' and it will download the image using base64',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7036']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("responseContentTypeImage");`,
                    // @formatter:on
                },
                {
                    No: 1337,
                    Id: '350',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/responseContentTypeImage',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains("GIF89a");`,
                    // @formatter:on
                },
                {
                    No: 1338,
                    Id: '351',
                    TestName: 'Create new custom API with g.res.contentType = \'asdf\' and it will download the image using base64',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7037']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("responseContentTypeUnknown");`,
                    // @formatter:on
                },
                {
                    No: 1339,
                    Id: '352',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/responseContentTypeUnknown',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains("data:asdf;base64");`,
                    // @formatter:on
                },
                {
                    TestName: '353 to 358 for ticket 700',
                },
                {
                    No: 1340,
                    Id: '353',
                    TestName: 'Create new custom API to check Deep with only the given source_key name',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7038']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkDeepSourceKey");`,
                    // @formatter:on
                },
                {
                    No: 1341,
                    Id: '354',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/checkDeepSourceKey',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(resp.data[0].owner_id).have.any.key('customer_id');
                    `,
                    // @formatter:on
                },
                {
                    No: 1342,
                    Id: '355',
                    TestName: 'Create new custom API to check Double Deep with only the given source_key name',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkDoubleDeepSourceKey");`,
                    // @formatter:on
                },
                {
                    No: 1343,
                    Id: '356',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/checkDoubleDeepSourceKey',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(resp.data[0].owner_id.shipping_id).have.any.key('total');
                    `,
                    // @formatter:on
                },
                {
                    No: 1344,
                    Id: '357',
                    TestName: 'Create custom API that will get different error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7040']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkErrorInDeepSourceKey");`,
                    // @formatter:on
                },
                {
                    No: 1345,
                    Id: '358',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/checkErrorInDeepSourceKey',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.e0.data[0].owner_id.shipping_id.customer_id).have.any.keys('first_name');
                        expect(resp.data.e1.data.length).gte(1);
                        expect(resp.data.e1.errors[0].code).eql(400);
                        expect(resp.data.e1.errors[0].field).eql('asdf');
                        expect(resp.data.e1.errors[0].type).eql('schemaKeyNotFound');
                        expect(resp.data.e1.errors[0].message).contains("Unable to find property 'asdf' in schema of");
                        expect(resp.data.e1.errors[1].code).eql(400);
                        expect(resp.data.e1.errors[1].message).eql("Unable to find collection for s_key:'asdf', You can provide it in schema or deep by 't_col' property.");

                        expect(resp.data.e2.data.length).gte(1);
                        expect(resp.data.e2.data[0].owner_id).have.any.keys("first_name");
                        expect(resp.data.e2.errors[0].code).eql(400);
                        expect(resp.data.e2.errors[0].field).eql('asdf');
                        expect(resp.data.e2.errors[0].type).eql('schemaKeyNotFound');
                        expect(resp.data.e2.errors[0].message).contains("Unable to find property 'asdf' in schema of");
                        expect(resp.data.e2.errors[1].code).eql(400);
                        expect(resp.data.e2.errors[1].message).eql("Unable to find collection for s_key:'asdf', You can provide it in schema or deep by 't_col' property.");

                        expect(resp.data.e3.data.length).gte(1);
                        expect(resp.data.e3.data[0].owner_id).have.any.keys("first_name");
                        expect(resp.data.e3.errors[0].code).eql(400);
                        expect(resp.data.e3.errors[0].message).eql("Unable to find collection for s_key:'owner_id.last_name', You can provide it in schema or deep by 't_col' property.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1346,
                    Id: '359',
                    TestName: 'In custom API, when we do not return anything in API code and set the g.output in prehook. The API response get the value of the prehook g.output',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("preHookReturnTest");`,
                    // @formatter:on
                },
                {
                    No: 1347,
                    Id: '360',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/preHookReturnTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('Return value');`,
                    // @formatter:on
                },
                {
                    TestName: 'skipHookRunning 361 to 368 for ticket 731',
                },
                {
                    No: 1348,
                    Id: '361',
                    TestName: 'Create Pre hook with Schema_Get_All call',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8010']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['361'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1349,
                    Id: '362',
                    TestName: 'Create custom API with get_all code in which above we added preHook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("skipHookRunningTest");`,
                    // @formatter:on
                },
                {
                    No: 1350,
                    Id: '363',
                    TestName: 'Use above custom api, get circular dependency error, here we skip the pre hook of the Get_All API',
                    Url: '/custom-api/$admin_path/skipHookRunningTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1351,
                    Id: '364',
                    TestName: 'Create Post hook with Schema_Get_All call',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8012']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['361']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1352,
                    Id: '365',
                    TestName: 'Use above custom api, get circular dependency error, here we skip the post hook of the Get_All API',
                    Url: '/custom-api/$admin_path/skipHookRunningTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1353,
                    Id: '366',
                    TestName: 'Create Pre/Post hook with Schema_Get_All call',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8013']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['361']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1354,
                    Id: '367',
                    TestName: 'Use above custom api, get circular dependency error, here we skip the pre/post hook of the Get_All API',
                    Url: '/custom-api/$admin_path/skipHookRunningTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1355,
                    Id: '368',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['361'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['361']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['361'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Unwanted characters issue fixed from logs 369 to 372A for ticket 731',
                },
                {
                    No: 1356,
                    Id: '369',
                    TestName: 'Create Pre hook with Schema_Get_All call with console.log code',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8014']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['369'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1357,
                    Id: '370',
                    TestName: 'Hit the above get all API',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1358,
                    Id: '371',
                    TestName: 'Get console logs and check above API logs',
                    Url: '/sites/instances/$admin_path/get-console-logs',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('authAMUser:');`,
                    // @formatter:on
                },
                {
                    No: 1359,
                    Id: '372',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['369'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['369']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['369'];`,
                    // @formatter:on
                },
                {
                    No: 1360,
                    Id: '372A',
                    TestName: 'Clear console logs',
                    Url: '/sites/instances/$admin_path/clear-console-logs',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'Run Pre/post hook code of GET_ALL API on native process 373 to 377 for ticket 731',
                },
                {
                    No: 1361,
                    Id: '373',
                    TestName: 'Create Pre hook with runOnNativeProcess:true',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['373'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1362,
                    Id: '374',
                    TestName: 'Hit the above get all API',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('API Maker');`,
                    // @formatter:on
                },
                {
                    No: 1363,
                    Id: '375',
                    TestName: 'Create Post hook with runOnNativeProcess:true',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['373']);
                        body.postHooks = body.preHooks;
                        body.preHooks = [];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.postHooks.length).eql(1);
                        expect(resp.data.preHooks.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 1364,
                    Id: '376',
                    TestName: 'Hit the above get all API',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('API Maker');`,
                    // @formatter:on
                },
                {
                    No: 1365,
                    Id: '377',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['373'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['373']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['373'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Run Pre/post hook code of Custom API on native process 378 to 379 for ticket 731',
                },
                {
                    No: 1366,
                    Id: '378',
                    TestName: 'Create custom API with nativeRun true',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("nativeRunTest");`,
                    // @formatter:on
                },
                {
                    No: 1367,
                    Id: '379',
                    TestName: 'Use above custom api with runOnNativeProcess : true',
                    Url: '/custom-api/$admin_path/nativeRunTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: '380 to 382 : bytes a custom API answers with go out as they are (a proxy of files, as chat-file of SAVA)',
                },
                {
                    No: 5459,
                    Id: '380',
                    TestName: 'Save a public custom API on the native process whose code leaves the bytes of a picture as g.res.output',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body10').default.bytesAsTheAnswer();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('bytesAsTheAnswer');`,
                    // @formatter:on
                },
                {
                    No: 5460,
                    Id: '381',
                    TestName: 'Use above API : the bytes of the picture, as the kind g.res.contentType names, with the headers of its code',
                    Url: '/custom-api/$admin_path/bytesAsTheAnswer',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        // Not the error ERR_INVALID_ARG_TYPE ("Received type object") : the bytes. "resp" is their UTF-8 reading, so they are downloaded again.
                        expect(respHeaders['content-type']).eql('application/octet-stream');
                        expect(respHeaders['content-disposition']).eql("inline; filename*=UTF-8''a%20b.png");
                        expect(respHeaders['cache-control']).eql('public, max-age=31536000, immutable');
                        const fileResp = await require('undici/index.js').request(finalUrl, { method: 'GET', headers: test.Headers, body: '{}' });
                        expect(fileResp.statusCode).eql(200);
                        const fileBytes = Buffer.from(await fileResp.body.arrayBuffer());
                        expect(fileBytes.toString('base64')).eql(require('../data/ts/Body10').PIXEL_PNG_BASE64);
                    `,
                    // @formatter:on
                },
                {
                    No: 5461,
                    Id: '382',
                    TestName: 'Use above API so that its code names image/png and returns the bytes : they go out as image/png',
                    Url: '/custom-api/$admin_path/bytesAsTheAnswer?kind=image%2Fpng&returned=true',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['content-type']).eql('image/png');
                        expect(respHeaders['content-disposition']).eql("inline; filename*=UTF-8''a%20b.png");
                        const fileResp = await require('undici/index.js').request(finalUrl, { method: 'GET', headers: test.Headers, body: '{}' });
                        expect(fileResp.statusCode).eql(200);
                        const fileBytes = Buffer.from(await fileResp.body.arrayBuffer());
                        expect(fileBytes.toString('base64')).eql(require('../data/ts/Body10').PIXEL_PNG_BASE64);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 1368,
                    Id: '1',
                    TestName: 'Set wrong instance name and save',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1030']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('cn1');`,
                    // @formatter:on
                },
                {
                    No: 1369,
                    Id: '2',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/cn1',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Instance with name");`,
                    // @formatter:on
                },
                {
                    No: 1370,
                    Id: '3',
                    TestName: 'Set wrong databse name and save',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1031']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('cn2');`,
                    // @formatter:on
                },
                {
                    No: 1371,
                    Id: '4',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/cn2',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Schema is not defined for this collection");`,
                    // @formatter:on
                },
                {
                    No: 1372,
                    Id: '5',
                    TestName: 'Can not use SAVE API because its not public API and required authorization',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1032']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('cn3');`,
                    // @formatter:on
                },
                {
                    No: 1373,
                    Id: '6',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/cn3',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        testGlobals.token = this.temp.token;
                        delete this.temp.token;
                    `,
                    // @formatter:on
                },
                {
                    No: 1374,
                    Id: '7',
                    TestName: 'Remove main function and get error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1100']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('mainNotDefine');`,
                    // @formatter:on
                },
                {
                    No: 1375,
                    Id: '8',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/mainNotDefine',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).match(/main is not defined|Can't find variable: main/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */`,
                    // @formatter:on
                },
                {
                    No: 1376,
                    Id: '9',
                    TestName: 'Give empty string as key name in redis.getKey',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1101']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('redisGetKeyEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1377,
                    Id: '10',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/redisGetKeyEmptyString',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide keys as array of redis keys in string.");`,
                    // @formatter:on
                },
                {
                    No: 1378,
                    Id: '11',
                    TestName: 'Give empty string as key name in redis.setKey',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1102']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('redisSetKeyEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1379,
                    Id: '12',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/redisSetKeyEmptyString',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Property 'key' is required field.");`,
                    // @formatter:on
                },
                {
                    No: 1380,
                    Id: '13',
                    TestName: 'Give empty string as key name in redis.resetCacheCustomApis',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1103']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('resetCacheCustomApisEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1381,
                    Id: '14',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/resetCacheCustomApisEmptyString',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide name.");`,
                    // @formatter:on
                },
                {
                    No: 1382,
                    Id: '15',
                    TestName: 'Give empty string as instance name in redis.resetCacheDB',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1104']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('resetCacheDBEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1383,
                    Id: '16',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/resetCacheDBEmptyString',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide instance name.");`,
                    // @formatter:on
                },
                {
                    No: 1384,
                    Id: '17',
                    TestName: 'Give empty string as key name in redis.resetCacheSystemApis',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1105']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('resetCacheSystemApisEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1385,
                    Id: '18',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/resetCacheSystemApisEmptyString',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide name.");`,
                    // @formatter:on
                },
                {
                    No: 1386,
                    Id: '21',
                    TestName: 'Give empty string as key name in redis.removeKey',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1107']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('removeKeyEmptyString');`,
                    // @formatter:on
                },
                {
                    No: 1387,
                    Id: '22',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/removeKeyEmptyString',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue).true;`,
                    // @formatter:on
                },
                {
                    No: 1388,
                    Id: '23',
                    TestName: 'Give wrong key name in redis.removeKey',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1108']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('removeKeyWrongKey');`,
                    // @formatter:on
                },
                {
                    No: 1389,
                    Id: '24',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/removeKeyWrongKey',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue).true;`,
                    // @formatter:on
                },
                {
                    TestName: '29,30,31,32,33,34 tests for ticket 313',
                },
                {
                    No: 6484,
                    Id: '24xx',
                    TestName: 'Give two same variable name',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1111']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('sameVariableName');`,
                    // @formatter:on
                },
                {
                    No: 6485,
                    Id: '24x',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/sameVariableName',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Identifier 'getValue' has already been declared");`,
                    // @formatter:on
                },
                {
                    No: 1390,
                    Id: '31',
                    TestName: 'Give wrong instance name in resetCacheDB',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1112']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('resetCacheDBWrongInstance');`,
                    // @formatter:on
                },
                {
                    No: 1391,
                    Id: '32',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/resetCacheDBWrongInstance',
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Instance with name 'mysql_9' does not exist.");`,
                    // @formatter:on
                },
                {
                    No: 1392,
                    Id: '33',
                    TestName: 'Give wrong system API name in resetCacheSystemApis',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1113']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('resetCacheSystemAPIsWrongName');`,
                    // @formatter:on
                },
                {
                    No: 1393,
                    Id: '34',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/resetCacheSystemAPIsWrongName',
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find system API with name 'asdf'.");`,
                    // @formatter:on
                },
                {
                    TestName: '35,36 tests for ticket 300',
                },
                {
                    No: 1394,
                    Id: '35',
                    TestName: 'Give limit,skip to removeByQuery',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1122']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('removeByQueryLimitSkipNotAllow');`,
                    // @formatter:on
                },
                {
                    No: 1395,
                    Id: '36',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/removeByQueryLimitSkipNotAllow',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Only [instance], [database], [collection | table], [find] properties are allowed in sys.db.schema.removeByQuery.");`,
                    // @formatter:on
                },
                {
                    No: 1396,
                    Id: '37',
                    TestName: 'Save custom api with getToken using wrong user, we use the user which is not created by \'test\' AM user so we can not access that user token After 6-dec-2022 No need to provide token to API call which are inside the custom API. We just take care of custom API token. So, this test cases will not give error anymore.',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1145']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/wrongToken");
                        expect(resp.data.name).eql("wrongToken");
                    `,
                    // @formatter:on
                },
                {
                    No: 1397,
                    Id: '38',
                    TestName: 'Test above API',
                    Url: '/custom-api/$admin_path/wrongToken',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 404',
                },
                {
                    No: 1398,
                    Id: '39',
                    TestName: 'Error code save Custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('errorCodeCustomApi');`,
                    // @formatter:on
                },
                {
                    No: 1399,
                    Id: '40',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/errorCodeCustomApi',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[1]).contains("at topFun (MainSandbox.ts:9");
                        expect(resp.errors[0].stack[2]).contains("at main (MainSandbox.ts:4");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id'] = resp.headers['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1400,
                    Id: '40A',
                    TestName: 'We added logs before error. So we must have get that logs.',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("This log must be print");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id'];`,
                    // @formatter:on
                },
                 {
                    No: 1401,
                    Id: '41',
                    TestName: 'Error code save Secret',
                    Url: '/sites/secrets',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4002']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.keysCode = this.getEncryptedStringJwtSecret(body.keysCode, 'AM');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[0]).match(/secondFun is not defined|Can't find variable: secondFun/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                        expect(resp.errors[0].stack[1]).contains("at topFun (MainSandbox.ts:11");
                    `,
                    // @formatter:on
                },
               {
                    No: 1402,
                    Id: '43',
                    TestName: 'Error code save Instance API',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4003']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[1]).eq("    at topFun (MainSandbox.ts:9:28)");
                        expect(resp.errors[0].stack[2]).match(/    at (fn|anonymous) \\(MainSandbox.ts:7:24\\)/); /* V8 infers the name of an arrow function assigned to a const, JavaScriptCore (Bun sandbox) reports "anonymous". */
                    `,
                    // @formatter:on
                },
                {
                    No: 1403,
                    Id: '44',
                    TestName: 'Error code in pre hook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4004']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins_pre_hook']=resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1404,
                    Id: '45',
                    TestName: 'Error code in pre hook',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[1]).contains("at topFun ([pre_hook → pre1] MainSandbox.ts:5");
                        expect(resp.errors[0].stack[2]).contains("at main (MainSandbox.ts:3");
                        expect(resp.errors[0].message).match(/secondFun is not defined|Can't find variable: secondFun/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                    `,
                    // @formatter:on
                },
                {
                    No: 1405,
                    Id: '46',
                    TestName: 'Delete above instance-api-settings',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['ins_pre_hook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['ins_pre_hook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['ins_pre_hook'];`,
                    // @formatter:on
                },
                {
                    No: 1407,
                    Id: '48',
                    TestName: 'Set System API setting with error',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4009']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[0]).match(/TypeError: (Cannot read properties of null \\(reading 'split'\\)|null is not an object \\(evaluating '.*split'\\))/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                        expect(resp.errors[0].stack[1]).match(/at (fn|anonymous) \\(MainSandbox.ts:6/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                    `,
                    // @formatter:on
                },
                {
                    No: 1408,
                    Id: '54',
                    TestName: 'Add Utility class with error',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4012']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1409,
                    Id: '55',
                    TestName: 'Save Custom API which is use above Utility class',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4013']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1410,
                    Id: '56',
                    TestName: 'Test above API',
                    Url: '/custom-api/$admin_path/utilityClassWithErrorCode',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[0]).match(/TypeError: (Cannot read properties of null \\(reading 'split'\\)|null is not an object \\(evaluating '.*split'\\))/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                        expect(resp.errors[0].stack[1]).contains("at (utils/Italy.ts:4");
                    `,
                    // @formatter:on
                },
                {
                    Id: '57',
                    TestName: 'Save a custom API which gives its code 1 second (customApiTimeoutInSeconds), whose code takes 3',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    Id: '58',
                    TestName: 'Its code is stopped when the second of the API is over',
                    Url: '/custom-api/$admin_path/timedCustomApi',
                    // No x-am-sandbox-timeout : the harness sends one with every other request, and it would beat the
                    // second of the API.
                    Headers: {
                        'x-am-sandbox-timeout': null,
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain("API didn't respond in 1000ms.");`,
                    // @formatter:on
                },
                {
                    Id: '59',
                    TestName: 'A request which names more time (x-am-sandbox-timeout) is given that time',
                    Url: '/custom-api/$admin_path/timedCustomApi',
                    Headers: {
                        'x-am-sandbox-timeout': 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.late).eql(true);`,
                    // @formatter:on
                },
                {
                    Id: '60',
                    TestName: 'Save the same API on the native process (runOnNativeProcess)',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    Id: '61',
                    TestName: 'On the native process too its code is stopped when the second of the API is over',
                    Url: '/custom-api/$admin_path/timedCustomApiNative',
                    // No x-am-sandbox-timeout : the harness sends one with every other request, and it would beat the
                    // second of the API.
                    Headers: {
                        'x-am-sandbox-timeout': null,
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain("API didn't respond in 1000ms.");`,
                    // @formatter:on
                },
                {
                    Id: '62',
                    TestName: 'On the native process a request which names more time is given that time',
                    Url: '/custom-api/$admin_path/timedCustomApiNative',
                    Headers: {
                        'x-am-sandbox-timeout': 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.late).eql(true);`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
