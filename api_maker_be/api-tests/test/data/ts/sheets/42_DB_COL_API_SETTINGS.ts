import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'DB COL API SETTINGS',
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
                    TestName: 'SCHEMA_GET_ALL From 1 - 18 test cases test priority level of API_SETTING > COLLECTION_SETTING > DB_SETTING',
                },
                {
                    No: 3208,
                    Id: '1',
                    TestName: 'Add API settings with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("SCHEMA_GET_ALL");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3209,
                    Id: '2',
                    TestName: 'Hit get all API without x-am-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3210,
                    Id: '3',
                    TestName: 'Hit get all API with x-am-authorization and get success',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3211,
                    Id: '4',
                    TestName: 'Add Collection settings with accessType: IS_PUBLIC',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__COLLECTION_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['col_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3212,
                    Id: '5',
                    TestName: 'Hit get all API without x-am-authorization, The API_setting has more priority than collection_setting',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3213,
                    Id: '6',
                    TestName: 'Hit get all API with x-am-authorization and get success',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3214,
                    Id: '7',
                    TestName: 'Add DB settings with accessType: IS_PUBLIC',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5052']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__DATABASE_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3215,
                    Id: '8',
                    TestName: 'Hit get all API without x-am-authorization, The API_setting has more priority than database_setting',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3216,
                    Id: '9',
                    TestName: 'Hit get all API with x-am-authorization and get success',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3217,
                    Id: '10',
                    TestName: 'Delete GET_ALL API settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['api_setting']._id);`,
                    // @formatter:on
                },
                {
                    No: 3218,
                    Id: '11',
                    TestName: 'Update Collection setting with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings/$admin_path/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5053']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['col_setting']._id);
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3219,
                    Id: '12',
                    TestName: 'Hit get all API without x-am-authorization, The Collection_setting has more priority than database_setting',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3220,
                    Id: '13',
                    TestName: 'Hit get all API with x-am-authorization and get success',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3221,
                    Id: '14',
                    TestName: 'Delete Collection settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['col_setting']._id);`,
                    // @formatter:on
                },
                {
                    No: 3222,
                    Id: '15',
                    TestName: 'Update DB setting with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings/$admin_path/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5054']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3223,
                    Id: '16',
                    TestName: 'Hit get all API without x-am-authorization, The DB_setting has access_type:TOKEN_ACCESS',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3224,
                    Id: '17',
                    TestName: 'Hit get all API with x-am-authorization and get success',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3225,
                    Id: '18',
                    TestName: 'Delete DB settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_BULK_INSERT From 19 - 41 test cases test priority level of API_SETTING > COLLECTION_SETTING > DB_SETTING',
                },
                {
                    No: 3226,
                    Id: '19',
                    TestName: 'Add API settings with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("SCHEMA_POST_BULK_INSERT");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3227,
                    Id: '20',
                    TestName: 'Hit Save_single_multiple API without x-am-authorization and get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3228,
                    Id: '21',
                    TestName: 'Hit Save_single_multiple API with x-am-authorization and get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql("Navnax");`,
                    // @formatter:on
                },
                {
                    No: 3229,
                    Id: '22',
                    TestName: 'Delete above added customer',
                    Method: 'delete',
                    Params: '/Navnax/first_name',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3230,
                    Id: '23',
                    TestName: 'Add Collection settings with accessType: IS_PUBLIC',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__COLLECTION_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['col_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3231,
                    Id: '24',
                    TestName: 'Hit Save_single_multiple API without x-am-authorization, The API_setting has more priority than collection_setting',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3232,
                    Id: '25',
                    TestName: 'Hit Save_single_multiple API with x-am-authorization and get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql("Navnax");`,
                    // @formatter:on
                },
                {
                    No: 3233,
                    Id: '26',
                    TestName: 'Delete above added customer',
                    Method: 'delete',
                    Params: '/Navnax/first_name',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3234,
                    Id: '27',
                    TestName: 'Add DB settings with accessType: IS_PUBLIC',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5052']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__DATABASE_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3235,
                    Id: '28',
                    TestName: 'Hit Save_single_multiple API without x-am-authorization, The API_setting has more priority than database_setting',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3236,
                    Id: '29',
                    TestName: 'Hit Save_single_multiple API with x-am-authorization and get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql("Navnax");`,
                    // @formatter:on
                },
                {
                    No: 3237,
                    Id: '30',
                    TestName: 'Delete above added customer',
                    Method: 'delete',
                    Params: '/Navnax/first_name',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3238,
                    Id: '31',
                    TestName: 'Delete GET_ALL API settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['api_setting']._id);`,
                    // @formatter:on
                },
                {
                    No: 3239,
                    Id: '32',
                    TestName: 'Update Collection setting with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings/$admin_path/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5053']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['col_setting']._id);
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3240,
                    Id: '33',
                    TestName: 'Hit Save_single_multiple API without x-am-authorization, The Collection_setting has more priority than database_setting',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3241,
                    Id: '34',
                    TestName: 'Hit Save_single_multiple API with x-am-authorization and get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql("Navnax");`,
                    // @formatter:on
                },
                {
                    No: 3242,
                    Id: '35',
                    TestName: 'Delete above added customer',
                    Method: 'delete',
                    Params: '/Navnax/first_name',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3243,
                    Id: '36',
                    TestName: 'Delete Collection settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['col_setting']._id);`,
                    // @formatter:on
                },
                {
                    No: 3244,
                    Id: '37',
                    TestName: 'Update DB setting with accessType: TOKEN_ACCESS',
                    Url: '/sites/instance-api-settings/$admin_path/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5054']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3245,
                    Id: '38',
                    TestName: 'Hit Save_single_multiple API without x-am-authorization, The DB_setting has access_type:TOKEN_ACCESS',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = 'Bhavesh';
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
                    No: 3246,
                    Id: '39',
                    TestName: 'Hit Save_single_multiple API with x-am-authorization and get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5055']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql("Navnax");`,
                    // @formatter:on
                },
                {
                    No: 3247,
                    Id: '40',
                    TestName: 'Delete above added customer',
                    Method: 'delete',
                    Params: '/Navnax/first_name',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3248,
                    Id: '41',
                    TestName: 'Delete DB settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_ALL test CACHE From 42 - 54 test cases test priority level of COLLECTION_SETTING > DB_SETTING',
                },
                {
                    No: 3249,
                    Id: '42',
                    TestName: 'Add Collection settings with enableCaching: true',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5056']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__COLLECTION_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['col_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3250,
                    Id: '43',
                    TestName: 'Hit get all API and get \'x-am-data-source:api\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 3251,
                    Id: '44',
                    TestName: 'Hit get all API and get \'x-am-data-source:cache\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("cache");`,
                    // @formatter:on
                },
                {
                    No: 3252,
                    Id: '45',
                    TestName: 'Add DB settings with enableCaching: false',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5058']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__DATABASE_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_setting'] = resp.data;`,
                    // @formatter:on
                },
                {
                    // The settings of the database were saved : an answer which was kept before is given to nobody after it.
                    No: 3253,
                    Id: '46',
                    TestName: 'Hit get all API and get \'x-am-data-source:api\', the settings of the database were saved after the answer was kept',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 6657,
                    Id: '47',
                    TestName: 'Hit get all API and get \'x-am-data-source:cache\', collection_setting has caching:true and db_setting has caching:false',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("cache");`,
                    // @formatter:on
                },
                {
                    No: 3254,
                    Id: '48',
                    TestName: 'Delete Collection settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['col_setting']._id);`,
                    // @formatter:on
                },
                {
                    No: 3255,
                    Id: '49',
                    TestName: 'Hit get all API and get \'x-am-data-source:api\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 3256,
                    Id: '50',
                    TestName: 'Hit get all API and get \'x-am-data-source:api\', because db_setting has caching:false',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 3257,
                    Id: '51',
                    TestName: 'Update DB setting with enableCaching: true',
                    Url: '/sites/instance-api-settings/$admin_path/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5057']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);
                        body.user = ST.g.adminUser._id;
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 3258,
                    Id: '52',
                    TestName: 'Hit get all API and get \'x-am-data-source:api\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("api");`,
                    // @formatter:on
                },
                {
                    No: 3259,
                    Id: '53',
                    TestName: 'Hit get all API and get \'x-am-data-source:cache\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql("cache");`,
                    // @formatter:on
                },
                {
                    No: 3260,
                    Id: '54',
                    TestName: 'Delete DB settings',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['db_setting']._id);`,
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
            tests: [],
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
