import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'AUTHORIZATION TOKEN',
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
                    No: 5752,
                    Id: '1',
                    TestName: 'Get Secret',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            isDefault: true,
                        },
                        select: {
                            name: 1,
                            active: 1,
                            isDefault: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("S3 Service");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['secret'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 5753,
                    Id: '2',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/addin_db/aipl_contacts?limit=5',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5754,
                    Id: '4',
                    TestName: 'Get Token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1092']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['x-am-user-authorization'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5755,
                    Id: '5',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/addin_db/aipl_contacts?limit=5',
                    Method: 'GET',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5756,
                    Id: '6',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1091']();`,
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
                        expect(resp.data.path).eql("/amdbAuthorization");
                        expect(resp.data.name).eql("amdbAuthorization");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['amdbAuthorizationId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5757,
                    Id: '7',
                    TestName: 'Check in mongodb',
                    Url: '/custom-api/$admin_path/amdbAuthorization',
                    Body: {
                        instance: 'mongodb',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5758,
                    Id: '8',
                    TestName: 'Check in mysql_8',
                    Url: '/custom-api/$admin_path/amdbAuthorization',
                    Body: {
                        instance: 'mysql_8',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5761,
                    Id: '11',
                    TestName: 'Check in mariadb',
                    Url: '/custom-api/$admin_path/amdbAuthorization',
                    Body: {
                        instance: 'mariadb',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5762,
                    Id: '12',
                    TestName: 'Check in postgresql',
                    Url: '/custom-api/$admin_path/amdbAuthorization',
                    Body: {
                        instance: 'postgresql',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5763,
                    Id: '13',
                    TestName: 'Create Event',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'authoriaztion_AMDB_Event',
                        isAutomaticallyTriggerOnApiHit: null,
                        user: '',
                        triggerOnApis: [],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['above_event_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5764,
                    Id: '14',
                    TestName: 'Add Listner to Event',
                    Url: '/sites/am-events/$above_event_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1093']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$above_event_id', this.temp['above_event_id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5765,
                    Id: '15',
                    TestName: 'Create custom API for Event Run',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1094']();`,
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
                        expect(resp.data.path).eql("/authCustApiEventCall");
                        expect(resp.data.name).eql("authCustApiEventCall");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['amdbAuthorizationId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5766,
                    Id: '16',
                    TestName: 'Check in mongodb',
                    Url: '/custom-api/$admin_path/authCustApiEventCall',
                    Body: {
                        instance: 'mongodb',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5767,
                    Id: '17',
                    TestName: 'Check in mysql_8',
                    Url: '/custom-api/$admin_path/authCustApiEventCall',
                    Body: {
                        instance: 'mysql_8',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5770,
                    Id: '20',
                    TestName: 'Check in mariadb',
                    Url: '/custom-api/$admin_path/authCustApiEventCall',
                    Body: {
                        instance: 'mariadb',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5771,
                    Id: '21',
                    TestName: 'Check in postgresql',
                    Url: '/custom-api/$admin_path/authCustApiEventCall',
                    Body: {
                        instance: 'postgresql',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5772,
                    Id: '22',
                    TestName: 'Create Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1095']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['authCustApiSechedulerCallId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5773,
                    Id: '24',
                    TestName: 'Create Collection Settings mongodb',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1096']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5774,
                    Id: '25',
                    TestName: 'Update Above Collection mongodb',
                    Url: '/sites/instance-api-settings/$above_collection_id/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1097']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5775,
                    Id: '26',
                    TestName: 'Get Token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1098']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['x-am-user-authorization'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5776,
                    Id: '27',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/inventory/orders?limit=5',
                    Method: 'GET',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5777,
                    Id: '27A',
                    TestName: 'Delete saved above collection setting',
                    Url: '/sites/instance-api-settings/$above_collection_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);`,
                    // @formatter:on
                },
                {
                    No: 5778,
                    Id: '28',
                    TestName: 'Create Collection Settings mariadb',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1096']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5779,
                    Id: '29',
                    TestName: 'Update Above Collection mariadb',
                    Url: '/sites/instance-api-settings/$above_collection_id/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1097']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5780,
                    Id: '30',
                    TestName: 'Get Token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1098']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['x-am-user-authorization'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5781,
                    Id: '31',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/inventory/orders?limit=5',
                    Method: 'GET',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5782,
                    Id: '31A',
                    TestName: 'Delete saved above collection setting',
                    Url: '/sites/instance-api-settings/$above_collection_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);`,
                    // @formatter:on
                },
                {
                    No: 5788,
                    Id: '36',
                    TestName: 'Create Collection Settings postgresql',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1096']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5789,
                    Id: '37',
                    TestName: 'Update Above Collection postgresql',
                    Url: '/sites/instance-api-settings/$above_collection_id/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1097']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5790,
                    Id: '38',
                    TestName: 'Get Token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1098']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['x-am-user-authorization'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5791,
                    Id: '39',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/inventory/orders?limit=5',
                    Method: 'GET',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5792,
                    Id: '39A',
                    TestName: 'Delete saved above collection setting',
                    Url: '/sites/instance-api-settings/$above_collection_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);`,
                    // @formatter:on
                },
                {
                    No: 5793,
                    Id: '40',
                    TestName: 'Create Collection Settings mysql_8',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1096']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5794,
                    Id: '41',
                    TestName: 'Update Above Collection mysql_8',
                    Url: '/sites/instance-api-settings/$above_collection_id/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1097']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5795,
                    Id: '42',
                    TestName: 'Get Token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1098']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['x-am-user-authorization'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5796,
                    Id: '43',
                    TestName: 'Get Instance Data',
                    Url: '/gen/$admin_path/mongodb/inventory/orders?limit=5',
                    Method: 'GET',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['x-am-user-authorization'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5797,
                    Id: '43A',
                    TestName: 'Delete saved above collection setting',
                    Url: '/sites/instance-api-settings/$above_collection_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$above_collection_id', this.temp['collectionId']);`,
                    // @formatter:on
                },
                {
                    TestName: '48 to 57 For ticket 481, 260',
                },
                {
                    No: 5803,
                    Id: '49',
                    TestName: 'Create collection settings for orders table',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins_setting'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5804,
                    Id: '50',
                    TestName: 'Get token to set in x-am-user-authorization in below custom API call',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5805,
                    Id: '51',
                    TestName: 'Create custom API, in which we provide authTokenAMDB > collection which is in the secret and we got an error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5009']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("overrideUserAuthorizationWithWrongCollection");`,
                    // @formatter:on
                },
                {
                    No: 5806,
                    Id: '53',
                    TestName: 'Create custom API for test override user authorization which is added in above collection settings 06-dec-2022, we Do not need to add token in API which is use inside the custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("overrideUserAuthorization");`,
                    // @formatter:on
                },
                {
                    No: 5807,
                    Id: '54',
                    TestName: 'Use above custom API',
                    Url: '/custom-api/$admin_path/overrideUserAuthorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['token'];`,
                    // @formatter:on
                },
                {
                    No: 5808,
                    Id: '55',
                    TestName: 'get multiple user token & use of \'condition\'',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5010']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].token.length).gte(1);
                        expect(resp.data[1].token.length).gte(1);
                        expect(resp.data[0].refresh_token.length).gte(1);
                        expect(resp.data[1].refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 5809,
                    Id: '56',
                    TestName: 'Delete instace api settings saved above',
                    Url: '/sites/instance-api-settings/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['ins_setting']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['ins_setting']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['ins_setting'];`,
                    // @formatter:on
                },
                {
                    TestName: '58 to 71 For ticket 479',
                },
                {
                    No: 5810,
                    Id: '58',
                    TestName: 'Get token & refresh_token using username and password',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['AM_refresh_token'] = resp.data[0].refresh_token;
                        this.temp['AM_DB_refresh_token'] = resp.data[1].refresh_token;
                        this.temp['AM_DB_token'] = resp.data[1].token;
                    `,
                    // @formatter:on
                },
                {
                    No: 5811,
                    Id: '59',
                    TestName: 'Get token using refresh_token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5017']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body[0].refresh_token = this.temp['AM_refresh_token'];
                        body[1].refresh_token = this.temp['AM_DB_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].token.length).gte(1);
                        expect(resp.data[1].token.length).gte(1);
                        expect(resp.data[0].refresh_token.length).gte(1);
                        expect(resp.data[1].refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 5812,
                    Id: '60',
                    TestName: 'Get error if we do not provide u, p or refresh_token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5018']();`,
                    // @formatter:on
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
                        expect(resp.errors[0].message).eql("Please provide token request with ['u', 'p'] or ['refresh_token'].");
                    `,
                    // @formatter:on
                },
                {
                    No: 5813,
                    Id: '61',
                    TestName: 'Get error if name provided but no u, p or refresh_token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5018']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.name = 'customers_token';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide token request with ['u', 'p'] or ['refresh_token'].");
                    `,
                    // @formatter:on
                },
                {
                    No: 5814,
                    Id: '62',
                    TestName: 'Get \'TestApiUser\' user _id',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if(item.name === "TestApiUser") this.temp['testApiUser_id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 5815,
                    Id: '63',
                    TestName: 'get token before \'TestApiUser\' gets another key of the secret',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['AM_refresh_token'];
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
                    No: 5816,
                    Id: '64',
                    TestName: 'The API user \'TestApiUser\' takes its password from another key of the secret',
                    Url: '/sites/api-users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['testApiUser_id']);
                        body.user = ST.g.adminUser._id.toString();
                        body.apiUserPasswordPath = 'common.nonce';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['testApiUser_id']);`,
                    // @formatter:on
                },
                {
                    No: 5817,
                    Id: '65',
                    TestName: 'Get token using refresh_token, but after change the password it will not success',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['AM_refresh_token'].toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 5818,
                    Id: '66',
                    TestName: 'The API user \'TestApiUser\' takes its password from its first key of the secret again',
                    Url: '/sites/api-users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['testApiUser_id']);
                        body.user = ST.g.adminUser._id.toString();
                        body.apiUserPasswordPath = 'common.apiUserPasswords.default';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['testApiUser_id']);`,
                    // @formatter:on
                },
                {
                    No: 5819,
                    Id: '67',
                    TestName: 'get AM_DB user token before update the that user using refresh_token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['AM_DB_refresh_token'];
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
                    No: 5820,
                    Id: '68',
                    TestName: 'Here we need to get new x-am-authorization token and set in the ST.g.token because in above test cases(63-66) we change the password of the Test user',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: ` await this.setNewToken();`,
                    // @formatter:on
                },
                {
                    No: 5821,
                    Id: '68A',
                    TestName: 'Update the user first_name',
                    Method: 'put',
                    Params: '/update-many',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5021']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-am-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token'];
                        test.Headers['x-am-authorization'] = this.temp['AM_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 5822,
                    Id: '69',
                    TestName: 'get AM_DB user token using refresh_token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['AM_DB_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 5823,
                    Id: '70',
                    TestName: 'Get token which is use in to the below test case',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.token.length).gte(1);
                        expect(resp.data.refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['AM_DB_token_1'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 5824,
                    Id: '71',
                    TestName: 'Revert above Update the user first_name',
                    Method: 'put',
                    Params: '/update-many',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5021']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.find.last_name = "DAVIS2";
                        body.updateData.last_name = "DAVIS";
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['AM_refresh_token'];
                        delete this.temp['AM_DB_refresh_token'];
                        delete this.temp['AM_DB_token'];
                        delete this.temp['AM_DB_token_1'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '72 to 161 for ticket : 566',
                },
                {
                    TestName: 'For custom APIs',
                },
                {
                    No: 5825,
                    Id: '72',
                    TestName: 'Create custom api which asks for the provider customers_token (authProviders)',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('"$tokenInfo"', "['customers_token']");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkAuthTokenInfoCustomAPI");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['checkAuthTokenInfoCustomAPI'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5826,
                    Id: '73',
                    TestName: 'Get token from countries collection, so it will not correct token',
                    Url: '/system-api/$admin_path/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5079']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['AM_DB_token_countries'] = resp.data[0].token;`,
                    // @formatter:on
                },
                {
                    No: 5827,
                    Id: '74',
                    TestName: 'wrong token pass, got error',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_countries'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(401);
                        expect(resp.errors[0].message).eql("Invalid token provided in 'x-am-user-authorization' header.");
                    `,
                    // @formatter:on
                },
                {
                    No: 5828,
                    Id: '75',
                    TestName: 'Get all customers and below get token of any customer',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['first_name'] = resp.data[0].first_name;
                        this.temp['last_name'] = resp.data[0].last_name;
                    `,
                    // @formatter:on
                },
                {
                    No: 5829,
                    Id: '76',
                    TestName: 'Get token from customers collection, which is correct and required',
                    Url: '/system-api/$admin_path/token',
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
                    No: 5830,
                    Id: '77',
                    TestName: 'Use above custom api and used token of "AM_DB_token", We will get data',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    Headers: {
                        'x-am-user-authorization': '',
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
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5831,
                    Id: '78',
                    TestName: 'set authProviders: [] in custom API (the API user token alone), update custom API',
                    Url: '/sites/functions/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['checkAuthTokenInfoCustomAPI']);
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('"$tokenInfo"', '[]');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkAuthTokenInfoCustomAPI");`,
                    // @formatter:on
                },
                {
                    No: 5832,
                    Id: '79',
                    TestName: 'Use above custom api without x-am-user-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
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
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5833,
                    Id: '80',
                    TestName: 'Make required both AM and AM_DB in custom API (authProviders names customers_token), update custom API',
                    Url: '/sites/functions/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['checkAuthTokenInfoCustomAPI']);
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('"$tokenInfo"', "['customers_token']");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkAuthTokenInfoCustomAPI");`,
                    // @formatter:on
                },
                {
                    No: 5834,
                    Id: '81',
                    TestName: 'Use above custom api without x-am-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        testGlobals.token = "";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 5835,
                    Id: '82',
                    TestName: 'Use above custom api without x-am-user-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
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
                    No: 5836,
                    Id: '83',
                    TestName: 'Now provide both x-am-authorization and x-am-user-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    Headers: {
                        'x-am-user-authorization': '',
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
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5837,
                    Id: '84',
                    TestName: '"IS_PUBLIC" has highest priority in Custom API, Make required both AM and AM_DB in custom API, yet we does not require to provide x-am-authorization and x-am-user-authorization',
                    Url: '/sites/functions/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['checkAuthTokenInfoCustomAPI']);
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('"$tokenInfo"', "['customers_token']");
                        body.functionBasicInfo = body.functionBasicInfo.replace("T.EAPIAccessType.TOKEN_ACCESS","T.EAPIAccessType.IS_PUBLIC");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkAuthTokenInfoCustomAPI");`,
                    // @formatter:on
                },
                {
                    No: 5838,
                    Id: '85',
                    TestName: 'Use above custom api without x-am-authorization and x-am-user-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        testGlobals.token = "";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: 'For System APIs',
                },
                {
                    No: 5839,
                    Id: '86',
                    TestName: 'Save system-api-settings for encrypt data system API',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.sysApiSettingCode = body.sysApiSettingCode.replace('"$tokenInfo"', "['customers_token']");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.authProviders).eql(['customers_token']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5840,
                    Id: '87',
                    TestName: 'Call encrypt data system API with x-am-user-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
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
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5841,
                    Id: '88',
                    TestName: 'Call encrypt data system API without x-am-user-authorization and get error',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5842,
                    Id: '89',
                    TestName: 'Set authProviders: [] in system API (the API user token alone), update system API',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.sysApiSettingCode=body.sysApiSettingCode.replace('"$tokenInfo"', '[]');
                        finalUrl = finalUrl.replace('$id', this.temp['sys-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5843,
                    Id: '90',
                    TestName: 'Call encrypt data system API without x-am-user-authorization and its work',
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
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5844,
                    Id: '91',
                    TestName: 'Make required both AM and AM_DB in system API (authProviders names customers_token), update system API',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.sysApiSettingCode=body.sysApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        finalUrl = finalUrl.replace('$id', this.temp['sys-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5845,
                    Id: '92',
                    TestName: 'Use above system api without x-am-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        testGlobals.token = "";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 5846,
                    Id: '93',
                    TestName: 'Use above system api without x-am-user-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5847,
                    Id: '94',
                    TestName: 'Now provide both x-am-authorization and x-am-user-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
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
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5848,
                    Id: '95',
                    TestName: '"IS_PUBLIC" has highest priority in System API, Make required both AM and AM_DB in System API, yet we does not require to provide x-am-authorization and x-am-user-authorization',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.sysApiSettingCode=body.sysApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        finalUrl = finalUrl.replace('$id', this.temp['sys-id']);
                        body.sysApiSettingCode=body.sysApiSettingCode.replace("T.EAPIAccessType.TOKEN_ACCESS","T.EAPIAccessType.IS_PUBLIC");
                    `,
                    // @formatter:on
                },
                {
                    No: 5849,
                    Id: '96',
                    TestName: 'Use above system api without x-am-user-authorization and x-am-authorization',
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
                        testGlobals.token = "";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5850,
                    Id: '97',
                    TestName: 'Delete above system-api-settings',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['sys-id']);`,
                    // @formatter:on
                },
                {
                    TestName: 'For Instance APIs',
                },
                {
                    No: 5851,
                    Id: '98',
                    TestName: 'Add API settings for customers > Get-all',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5852,
                    Id: '99',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5853,
                    Id: '100',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5854,
                    Id: '100A',
                    TestName: 'Update above setting and make it IS_PUBLIC',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace("T.EAPIAccessType.TOKEN_ACCESS","T.EAPIAccessType.IS_PUBLIC");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        finalUrl = finalUrl.replace('$id', this.temp['setting-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5855,
                    Id: '100B',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and it will work because of IS_PUBLIC',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5856,
                    Id: '101',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5857,
                    Id: '102',
                    TestName: 'Add Collection settings for customers',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5858,
                    Id: '103',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5859,
                    Id: '104',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5860,
                    Id: '104A',
                    TestName: 'Update above setting and make it IS_PUBLIC',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace("T.EAPIAccessType.TOKEN_ACCESS","T.EAPIAccessType.IS_PUBLIC");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";finalUrl = finalUrl.replace('$id', this.temp['setting-id']);
                        finalUrl = finalUrl.replace('$id', this.temp['setting-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5861,
                    Id: '104B',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and it will work because of IS_PUBLIC',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5862,
                    Id: '105',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5863,
                    Id: '106',
                    TestName: 'Add Database settings for customers',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5864,
                    Id: '107',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5865,
                    Id: '107A',
                    TestName: 'Update above setting and make it IS_PUBLIC',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace("T.EAPIAccessType.TOKEN_ACCESS","T.EAPIAccessType.IS_PUBLIC");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                        finalUrl = finalUrl.replace('$id', this.temp['setting-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 5866,
                    Id: '108',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and it will work because of IS_PUBLIC',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5867,
                    Id: '109',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5868,
                    Id: '110',
                    TestName: 'Add API settings for customers > Get-all, with authProviders: [customers_token]',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5869,
                    Id: '111',
                    TestName: 'Add Collection settings for customers, with authProviders: [], API setting will override Col setting',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', '[]');
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['col-setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5870,
                    Id: '112',
                    TestName: 'Call Get_all API with x-am-user-authorization and get success because We override Collection setting > API setting',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5871,
                    Id: '112A',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5872,
                    Id: '113',
                    TestName: 'Add Database settings for customers, with authProviders: []',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', '[]');
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db-setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5873,
                    Id: '114',
                    TestName: 'Call Get_all API with x-am-user-authorization, get success',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5874,
                    Id: '115',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5875,
                    Id: '116',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api-setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5876,
                    Id: '117',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['col-setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5877,
                    Id: '118',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['db-setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5878,
                    Id: '119',
                    TestName: 'Make required both AM and AM_DB in Instance API (authProviders names customers_token). Add API settings for customers > Get-all',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5879,
                    Id: '120',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5880,
                    Id: '121',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5881,
                    Id: '122',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 5882,
                    Id: '123',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5883,
                    Id: '124',
                    TestName: 'Make required both AM and AM_DB in Instance API (authProviders names customers_token). Add Collection settings for customers',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5884,
                    Id: '125',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5885,
                    Id: '126',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5886,
                    Id: '127',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 5887,
                    Id: '128',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5888,
                    Id: '129',
                    TestName: 'Make required both AM and AM_DB in Instance API (authProviders names customers_token). Add Database settings for inventory',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('"$tokenInfo"', "['customers_token']");
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5889,
                    Id: '130',
                    TestName: 'Call Get_all API with x-am-user-authorization',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5890,
                    Id: '131',
                    TestName: 'Call Get_all API without x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5891,
                    Id: '132',
                    TestName: 'Call Get_all API without x-am-user-authorization & x-am-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = "";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 5892,
                    Id: '133',
                    TestName: 'Delete above setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    No: 5893,
                    Id: '147',
                    TestName: 'Make \'One_Secret\' the default secret : in it \'common > authProviders\' names customers_token, which means all APIs require that token',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecretOne._id);`,
                    // @formatter:on
                },
                {
                    No: 5894,
                    Id: '148',
                    TestName: 'One secret is the default : \'S3 Service\' is not any more',
                    Url: '/sites/secrets/$id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecret._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.isDefault).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 5895,
                    Id: '150',
                    TestName: 'Call Get_all and provide x-am-user-authorization and get success',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5896,
                    Id: '151',
                    TestName: 'Call Get_all and don not provide x-am-user-authorization and get error',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5897,
                    Id: '152',
                    TestName: 'Call System API Encrypt data and provide x-am-user-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5898,
                    Id: '153',
                    TestName: 'Add system setting for ecryption system API',
                    Url: '/sites/system-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6068']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['encrypt-settings'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5899,
                    Id: '153',
                    TestName: 'Call System API Encrypt data and do not provide x-am-user-authorization and get error',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 5900,
                    Id: '154',
                    TestName: 'No authProviders in above custom API : the ones of the default secret apply',
                    Url: '/sites/functions/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['checkAuthTokenInfoCustomAPI']);
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('authProviders: "$tokenInfo"', '');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("checkAuthTokenInfoCustomAPI");`,
                    // @formatter:on
                },
                {
                    No: 5901,
                    Id: '155',
                    TestName: 'Call above Custom API with x-am-user-authorization',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5902,
                    Id: '156',
                    TestName: 'Call above Custom API without x-am-user-authorization and get error',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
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
                    No: 5903,
                    Id: '157',
                    TestName: 'authProviders: [] in above custom API : no provider, whatever the secret names',
                    Url: '/sites/functions/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['checkAuthTokenInfoCustomAPI']);
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo = body.functionBasicInfo.replace('"$tokenInfo"', '[]');
                    `,
                    // @formatter:on
                },
                {
                    No: 5904,
                    Id: '158',
                    TestName: 'Call above Custom API without x-am-user-authorization : the token of the API user is enough',
                    Url: '/custom-api/$admin_path/checkAuthTokenInfoCustomAPI',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getAllCustomers.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 5905,
                    Id: '160',
                    TestName: 'Make \'One_Secret\' un-default,',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', ST.g.apiSecretOne._id);`,
                    // @formatter:on
                },
                {
                    No: 5906,
                    Id: '161',
                    TestName: 'Make \'S3 Service\' default secret',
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
                    No: 6505,
                    Id: '162',
                    TestName: 'Remove the settings of the system API : other sheets make their own',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['encrypt-settings']);`,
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
                method: 'post',
            },
            tests: [],
        },
    ],
};

export default data;
