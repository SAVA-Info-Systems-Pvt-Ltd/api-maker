import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'OTHERS ALL DB',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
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
                    TestName: 'getTotalCount test cases ticket 106',
                },
                {
                    TestName: 'Instance Schema APIs',
                },
                {
                    No: 3102,
                    Id: '1',
                    TestName: 'Get all Schema API with getTotalCount',
                    Method: 'get',
                    Params: '?getTotalCount=true',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3103,
                    Id: '2',
                    TestName: 'Get all by stream API with getTotalCount',
                    Method: 'get',
                    Params: '/stream?getTotalCount=true',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: 'In Get by Id, we can not get totalCount',
                },
                {
                    TestName: 'In Save single/multiple we can not get totalCount',
                },
                {
                    TestName: 'In Master save/update we can not get totalCount',
                },
                {
                    TestName: 'In Array Operations we can not get totalCount',
                },
                {
                    TestName: 'In UpdateById we can not get totalCount',
                },
                {
                    TestName: 'In UpdateMany we can not get totalCount',
                },
                {
                    TestName: 'In ReplaceById we can not get totalCount',
                },
                {
                    TestName: 'In RemoveById we can not get totalCount',
                },
                {
                    No: 3104,
                    Id: '3',
                    TestName: 'Query for Get data API with getTotalCount',
                    Method: 'post',
                    Params: '/query',
                    Body: {
                        find: {},
                        getTotalCount: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3105,
                    Id: '4',
                    TestName: 'Query for Get data stream API with getTotalCount',
                    Method: 'post',
                    Params: '/query-stream',
                    Body: {
                        getTotalCount: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: 'In Remove by query, we can not get totalCount',
                },
                {
                    TestName: 'In Aggregate, we can not get totalCount',
                },
                {
                    TestName: 'In Count, we can not get totalCount',
                },
                {
                    TestName: 'In Disctinct, we can not get totalCount',
                },
                {
                    TestName: 'In Disctinct with query, we can not get totalCount',
                },
                {
                    TestName: 'for ticket 407',
                },
                {
                    No: 3106,
                    Id: '5',
                    TestName: 'Save Multiple with validatorFun & conversionFun',
                    Collection: 'countries',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4000']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-meta': true,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("You can not save country_name as 'AHMEDABAD'");`,
                    // @formatter:on
                },
                {
                    TestName: '6 to 9 for ticket 369 For isValidDataForCustomAPI check 27_OTHERS >> VALIDATEDATA',
                },
                {
                    No: 3107,
                    Id: '6',
                    TestName: 'isValidDataForTable\' Method using for \'schemaKeyNotFound\' and \'required\' Error_type',
                    Url: '/system-api/$admin_path/is-valid-data-for-table',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5002']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instance = tab.tabSettings.ins;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].type).eql("schemaKeyNotFound");
                        expect(resp.data[0].field).eql("contact_email");
                        expect(resp.data[0].message).eql("Property not found in schema for key 'contact_email'.");
                        expect(resp.data[0].code).eql(400);
                        expect(resp.data[1].type).eql("invalidValue");
                        expect(resp.data[1].field).eql("shipping_id");
                        expect(resp.data[1].message).eql("'abc' is not a valid number for key 'shipping_id'.");
                        expect(resp.data[1].code).eql(400);
                        expect(resp.data[2].type).eql("required");
                        expect(resp.data[2].field).eql("first_name");
                        expect(resp.data[2].message).eql("Please provide valid 'first_name' field with type 'string'.");
                        expect(resp.data[2].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 3108,
                    Id: '7',
                    TestName: 'isValidDataForTable\' Method using for \'minLength\', \'maxLength\', \'max\', \'min\' error_type',
                    Url: '/system-api/$admin_path/is-valid-data-for-table',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5003']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instance = tab.tabSettings.ins;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.field === 'first_name') {
                                expect(item.message).eql("Property 'first_name' should have maximum length of '45'.");
                                expect(item.type).eql("maxLength");
                            }
                            if (item.field === 'last_name') {
                                expect(item.message).eql("Property 'last_name' should have minimum length of '2'.");
                                expect(item.type).eql("minLength");
                            }
                            if (item.field === 'pincode') {
                                expect(item.message).eql("Please provide minimum '1111' for 'pincode' field.");
                                expect(item.type).eql("min");
                            }
                            if (item.field === 'shipping_id') {
                                expect(item.message).eql("Please provide maximum '999999999' for 'shipping_id' field.");
                                expect(item.type).eql("max");
                            }
                            expect(item.code).eql(400);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3109,
                    Id: '8',
                    TestName: 'Get one customer to get phone number',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['phone'] = resp.data[0].phone;`,
                    // @formatter:on
                },
                {
                    No: 3110,
                    Id: '9',
                    TestName: 'isValidDataForTable\' Method using for \'unique\' error_type',
                    Url: '/system-api/$admin_path/is-valid-data-for-table',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5004']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instance = tab.tabSettings.ins;finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.data.phone = this.temp['phone'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].type).eql('unique');
                        expect(resp.data[0].field).eql('phone');
                        expect(resp.data[0].message).contains("Please provide unique value");
                        expect(resp.data[0].code).eql(400);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['phone'];`,
                    // @formatter:on
                },
                {
                    TestName: '10-13 for ticket 509',
                },
                {
                    No: 3111,
                    Id: '10',
                    TestName: 'Save Database settings for Inventory database, with enableCaching:true',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.databaseName).eql("inventory");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['id-10'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3112,
                    Id: '11',
                    TestName: 'Test Get_all for any collection from \'inventory\' database, and check cahing is enable or not',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(respHeaders['x-am-data-source']).eql("api");
                    `,
                    // @formatter:on
                },
                {
                    No: 3113,
                    Id: '12',
                    TestName: 'Test Get_all as above',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("cache");`,
                    // @formatter:on
                },
                {
                    No: 3114,
                    Id: '13',
                    TestName: 'Delete database setting, above added',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("$id", this.temp['id-10']);`,
                    // @formatter:on
                },
                {
                    TestName: '14 to 16 for ticket 570',
                },
                {
                    No: 3115,
                    Id: '14',
                    TestName: 'In Schema add conversions:{encryption:true} and do Get token with original user_name and password',
                    Url: '/system-api/$admin_path/token',
                    Collection: 'users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'users_token_' + tab.tabSettings.ins;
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
                    No: 3116,
                    Id: '15',
                    TestName: 'Try to add New data in users collection and check conversions:{encryption:true} is working or not',
                    Collection: 'users',
                    Params: '/save-single-or-multiple',
                    Body: {
                        user_name: 'Johny',
                        password: 'Doe',
                    },
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 3117,
                    Id: '16',
                    TestName: 'Get all \'users\' data and check above added user\'s password encrypted or not',
                    Collection: 'users',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(((_.find(resp.data, o=> o.user_name === "Johny")).password).length).gte(1);
                        expect((_.find(resp.data, o=> o.user_name === "Johny")).password).to.not.eql("Doe");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '16A to 16L : a DB user token works for the token generator which made it only',
                },
                {
                    No: 3118,
                    Id: '16A',
                    TestName: 'Create a second token generator on the same users table, with the same columns',
                    Url: '/sites/token-generators',
                    Body: {
                        name: '',
                        generatorType: 'DB_TOKEN_GENERATOR',
                        dbTokenGeneratorCode: '',
                        dbTokenGeneratorJS: '',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        const generator = (await this.commonSitesApiServiceCall('POST', this.getUrlFromUrlProperty('/sites/token-generators/query'), undefined, undefined, undefined, {
                            find: { name: 'users_token_' + tab.tabSettings.ins, user: ST.g.adminUser._id },
                            limit: 1,
                        }, undefined, undefined, false, true))[0];
                        body.name = 'users_twin_token_' + tab.tabSettings.ins;
                        body.dbTokenGeneratorCode = generator.dbTokenGeneratorCode.replace(generator.name, body.name);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.usernameColumn).eql('user_name');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['twin_generator_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3119,
                    Id: '16B',
                    TestName: 'Get all of the users table needs a token of the first token generator',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instanceName: '',
                        databaseName: 'inventory',
                        collectionName: 'users',
                        apiId: 'SCHEMA_GET_ALL',
                        instanceApiSettingCode: "import * as T from 'types';\nlet instanceApiSetting: T.IInstanceApiSettingsTypes = {\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['$token_generator'],\n};\nmodule.exports = instanceApiSetting;",
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.instanceApiSettingCode = body.instanceApiSettingCode.replace('$token_generator', 'users_token_' + tab.tabSettings.ins);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['twin_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3120,
                    Id: '16C',
                    TestName: 'Get token of the first token generator : it names its token generator and the admin user of it',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'users_token_' + tab.tabSettings.ins;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.user_name).eql('JENNIFER');
                        expect(payload.__amTokenGenerator).eql('users_token_' + tab.tabSettings.ins);
                        expect(payload.__amAdminUserId).eql(ST.g.adminUser._id.toString());
                        expect(payload.name).eql(undefined);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['twin_first_token'] = resp.data.token;
                        this.temp['twin_first_refresh_token'] = resp.data.refresh_token;
                    `,
                    // @formatter:on
                },
                {
                    No: 3121,
                    Id: '16D',
                    TestName: 'Get all users with that token',
                    Collection: 'users',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['twin_first_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3122,
                    Id: '16E',
                    TestName: 'The token of the API user sent as x-am-user-authorization is refused : it is no token of a token generator',
                    Collection: 'users',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = testGlobals.token;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors.length).eql(1);
                        expect(resp.errors[0].message).eql("Invalid token provided in 'x-am-user-authorization' header.");
                    `,
                    // @formatter:on
                },
                {
                    No: 3123,
                    Id: '16F',
                    TestName: 'Get token of the second token generator, for the same user with the same password',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'users_twin_token_' + tab.tabSettings.ins;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        const first = JSON.parse(Buffer.from(this.temp['twin_first_token'].split('.')[1], 'base64').toString());
                        expect(payload.__amTokenGenerator).eql('users_twin_token_' + tab.tabSettings.ins);
                        expect(payload.user_name).eql(first.user_name);
                        expect(payload.password).eql(first.password);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['twin_second_token'] = resp.data.token;
                        this.temp['twin_second_refresh_token'] = resp.data.refresh_token;
                    `,
                    // @formatter:on
                },
                {
                    No: 3124,
                    Id: '16G',
                    TestName: 'The token of the second token generator is refused, although its username and password match the users table',
                    Collection: 'users',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['twin_second_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors.length).eql(1);
                        expect(resp.errors[0].message).eql("Invalid token provided in 'x-am-user-authorization' header.");
                    `,
                    // @formatter:on
                },
                {
                    No: 3125,
                    Id: '16H',
                    TestName: 'The refresh_token of the second token generator gives no token of the first one',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: '',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'users_token_' + tab.tabSettings.ins;
                        body.refresh_token = this.temp['twin_second_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3126,
                    Id: '16I',
                    TestName: 'The refresh_token of the first token generator gives new tokens, which name the same token generator',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: '',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'users_token_' + tab.tabSettings.ins;
                        body.refresh_token = this.temp['twin_first_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.user_name).eql('JENNIFER');
                        expect(payload.__amTokenGenerator).eql('users_token_' + tab.tabSettings.ins);
                        expect(payload.__amAdminUserId).eql(ST.g.adminUser._id.toString());
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['twin_first_token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 3127,
                    Id: '16J',
                    TestName: 'Get all users with the token of that refresh',
                    Collection: 'users',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['twin_first_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3128,
                    Id: '16K',
                    TestName: 'Delete the setting of get all of the users table',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['twin_setting_id']);`,
                    // @formatter:on
                },
                {
                    No: 3129,
                    Id: '16L',
                    TestName: 'Delete the second token generator',
                    Url: '/sites/token-generators/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['twin_generator_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['twin_generator_id'];
                        delete this.temp['twin_setting_id'];
                        delete this.temp['twin_first_token'];
                        delete this.temp['twin_first_refresh_token'];
                        delete this.temp['twin_second_token'];
                        delete this.temp['twin_second_refresh_token'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '18 to 34 for ticket 578',
                },
                {
                    TestName: 'Test cases scenario 1. Set deep as query param in Schema_Get_All API of Products collection. Deep target col-customers 2. Set pre and post hooks in customers collection QUERY API, which set the keys "Apple" & "Samsung" >> Main test - A deep of an API reads the rows of the related table through its QUERY API as the caller reads them : its Pre/Post hooks run (a hook which keeps a person to their own rows keeps them there in a deep too). A deep made by code follows the code (skipHookRunning) : the hooks are skipped unless it asks for them. The internal queries of a save run no hook.',
                },
                {
                    No: 3130,
                    Id: '18',
                    TestName: 'Create Pre and Post hook in Customers > Query API. With system API setKey "Apple" & "Samsung"',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6000']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-18-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 3131,
                    Id: '19',
                    TestName: 'Now hit Products table with deep customers table.',
                    Collection: 'products',
                    Method: 'get',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'shipping_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let count = 0;
                        for (let item of resp.data) {if (typeof item.owner_id === 'object') count++;}
                        expect(count).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 3132,
                    Id: '20',
                    TestName: 'Get redis key "Apple" : the pre hook of the QUERY API of customers ran for the deep of the API, as for a call of that API',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'Apple',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('Watch');`,
                    // @formatter:on
                },
                {
                    No: 3133,
                    Id: '21',
                    TestName: 'Get redis key "Samsung" : the post hook ran too',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'Samsung',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('Galaxy');`,
                    // @formatter:on
                },
                {
                    No: 5600,
                    Id: '21A',
                    TestName: 'Save a custom API which reads products with a deep of customers from its code, without skipHookRunning',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-21A-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5601,
                    Id: '21B',
                    TestName: 'Call it : it empties "Apple" and "Samsung", its deep brings the customers, and no hook of the QUERY API of customers runs for code which does not ask for them',
                    Url: '/custom-api/$admin_path/deepFromCode',
                    Body: {
                        instance: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.instance = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deepened: true, apple: null, samsung: null });`,
                    // @formatter:on
                },
                {
                    No: 5602,
                    Id: '21C',
                    TestName: 'Remove the custom API',
                    Url: '/sites/functions/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-21A-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['common-21A-id'];`,
                    // @formatter:on
                },
                {
                    No: 3134,
                    Id: '22',
                    TestName: 'Save customers which has column \'phone\' which is unique:true',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6001']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 3135,
                    Id: '23',
                    TestName: 'Try to get redis key "Apple" value, it will be null because query API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'Apple',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3136,
                    Id: '24',
                    TestName: 'Try to get redis key "Samsung" value, it will be null because query API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'Samsung',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3137,
                    Id: '24A',
                    TestName: 'Delete above added customer\'s data',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_name: 'MB',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 3138,
                    Id: '25',
                    TestName: 'Add Pre | Post hook in Delete by id',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6003']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-25-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 3139,
                    Id: '26',
                    TestName: 'Add Pre | Post hook in Update by id',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6004']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-26-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 3140,
                    Id: '27',
                    TestName: 'Nested Save in multiple collection and make it failed. While remove it will use DELETE | PUT API.',
                    Collection: 'products',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6002']();`,
                    // @formatter:on
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.success).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 3141,
                    Id: '28',
                    TestName: 'Try to get redis key "MSI" value, it will be null because the API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'MSI',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3142,
                    Id: '29',
                    TestName: 'Try to get redis key "DELL" value, it will be null because the API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'DELL',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3143,
                    Id: '30',
                    TestName: 'Try to get redis key "PEN" value, it will be null because the API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'PEN',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3144,
                    Id: '31',
                    TestName: 'Try to get redis key "PENCIL" value, it will be null because the API called but the Pre/Post hooks are not execute.',
                    Url: '/system-api/test/get-redis-key',
                    Body: {
                        keys: 'PENCIL',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 3145,
                    Id: '32',
                    TestName: 'Delete above QUERY API hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-18-id'];`,
                    // @formatter:on
                },
                {
                    No: 3146,
                    Id: '33',
                    TestName: 'Delete above DELETE BY ID API hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-25-id'];`,
                    // @formatter:on
                },
                {
                    No: 3147,
                    Id: '34',
                    TestName: 'Delete above UPDATE BY ID API hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-26-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '35 & 36 for ticket 407',
                },
                {
                    No: 3148,
                    Id: '35',
                    TestName: 'Save Multiple. Test that validatorFun execute after all other validations. MinLength',
                    Collection: 'users',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6015']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("minLength");
                        expect(resp.errors[0].message).eql("Property 'user_name' should have minimum length of '5'.");
                        expect(resp.errors[1].type).eql("invalidValue");
                        expect(resp.errors[1].message).eql("You can not save user_name as 'SAVA'");
                    `,
                    // @formatter:on
                },
                {
                    No: 3149,
                    Id: '36',
                    TestName: 'Save Multiple. Test that validatorFun execute after all other validations. MaxLength',
                    Collection: 'users',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6015']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user_name = "APIMAKER_APIMAKER";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("maxLength");
                        expect(resp.errors[0].message).eql("Property 'user_name' should have maximum length of '15'.");
                        expect(resp.errors[1].type).eql("invalidValue");
                        expect(resp.errors[1].message).eql("You can not save user_name as 'APIMAKER_APIMAKER'");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '37 to 40 for ticket 603',
                },
                {
                    No: 3150,
                    Id: '37',
                    TestName: 'Set API setting in customers > Schema_get_all',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.collectionName = "customers";
                        body.databaseName = "inventory";
                        body.user = ST.g.adminUser._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("SCHEMA_GET_ALL");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['set-id']=resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3151,
                    Id: '38',
                    TestName: 'Get list of collection \'customers\' APIs and check is there API setting',
                    Url: '/sites/instances/$admin_path/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0].instanceId = this.getInstanceIdForTestCase(tab, sheetSettings);
                        body[0].instanceName = tab.tabSettings.ins;
                        finalUrl = finalUrl.replace("$admin_path", ST.g.adminUser.apiPath);
                        body[0].name = this.getCollectionNameForTestCase(test,tab,sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let obj = _.find(resp.data, o=>o.id==='SCHEMA_GET_ALL');
                        expect(obj.instanceApiSettings).eql(this.temp['set-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3152,
                    Id: '39',
                    TestName: 'Get list of another collection \'products\' and check is there API setting in same Get-all API',
                    Url: '/sites/instances/$admin_path/instance-api-list',
                    Collection: 'products',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0].instanceId = this.getInstanceIdForTestCase(tab, sheetSettings);
                        body[0].instanceName = tab.tabSettings.ins;
                        body[0].name = this.getCollectionNameForTestCase(test,tab,sheetSettings);
                        finalUrl = finalUrl.replace("$admin_path", ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let obj = _.find(resp.data, o=>o.id==='SCHEMA_GET_ALL');
                        expect(obj.instanceApiSettings).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 3153,
                    Id: '40',
                    TestName: 'Delete above API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['set-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['set-id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['set-id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Unique: true for multiple body objects',
                },
                {
                    No: 3154,
                    Id: '41',
                    TestName: 'Try to save multiple data in array and one of them is validate with unique:true and we will give an error with save-single-multiple',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8005']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("unique");
                        expect(resp.errors[0].field).eql("phone");
                        expect(resp.errors[0].message).eql("Please provide unique value '123456789' for key 'phone' in data index '1'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 3155,
                    Id: '42',
                    TestName: 'Try to save multiple data in array and one of them is validate with unique:true and we will give an error with Master-save',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8005']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("unique");
                        expect(resp.errors[0].field).eql("phone");
                        expect(resp.errors[0].message).eql("Please provide unique value '123456789' for key 'phone' in data index '0'.");
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    TestName: 'Instance Gen APIs',
                },
                {
                    No: 3156,
                    Id: '1',
                    TestName: 'Get all Gen API with getTotalCount',
                    Url: '/gen/$admin_path/mongodb/inventory/customers?getTotalCount=true',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3157,
                    Id: '2',
                    TestName: 'Get all by stream API with getTotalCount',
                    Url: '/gen/$admin_path/mongodb/inventory/customers/stream?getTotalCount=true',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3158,
                    Id: '3',
                    TestName: 'Query for Get data API with getTotalCount',
                    Url: '/gen/$admin_path/mongodb/inventory/customers/query',
                    Method: 'post',
                    Body: {
                        find: {},
                        getTotalCount: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3159,
                    Id: '4',
                    TestName: 'Query for Get data stream API with getTotalCount',
                    Url: '/gen/$admin_path/mongodb/inventory/customers/query-stream',
                    Method: 'post',
                    Body: {
                        getTotalCount: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.totalCount).gte(1);`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [],
        },
    ],
};

export default data;
