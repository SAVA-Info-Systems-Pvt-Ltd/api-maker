import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'SYSTEM APIS',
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
                    TestName: 'Secret Keys',
                },
                {
                    No: 1411,
                    Id: '1',
                    Doc: 'NA',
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
                    PostHook: `this.temp['common-1'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 1412,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Get secret keys',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            'common.secret',
                        ],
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
                    TestName: 'Redis Keys',
                },
                {
                    No: 1413,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Set Redis key',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'name',
                            value: 'bhavesh',
                            ttl: 10,
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1414,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Get Above Redis key',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'name',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0]).eql('bhavesh');`,
                    // @formatter:on
                },
                {
                    No: 1415,
                    Id: '5',
                    Doc: 'NA',
                    TestName: 'Get all secrets',
                    Url: '/sites/secrets/query',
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
                            if (item.isDefault === true) {
                                this.temp['default_secret'] = item;    }
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1416,
                    Id: '5A',
                    // An account always keeps a default secret : a save of isDefault:false on it makes one again. An
                    // inactive default is no default for the APIs : that is how an account comes to have none.
                    TestName: 'Update default secret to active:false',
                    Url: '/sites/secrets/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path',         this.temp['default_secret']._id);
                        body = this.temp['default_secret'];
                        body.active = false;
                    `,
                    // @formatter:on
                },
                {
                    No: 1417,
                    Id: '5B',
                    Doc: 'NA',
                    TestName: 'If there no any default secret key, Give error',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            'common.secret',
                        ],
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Default secret is not present in the system.");`,
                    // @formatter:on
                },
                {
                    No: 1418,
                    Id: '5C',
                    Doc: 'NA',
                    TestName: 'Update above secret to active:true, isDefault:true',
                    Url: '/sites/secrets/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path',         this.temp['default_secret']._id);
                        body = this.temp['default_secret'];
                        body.active = true;
                        body.isDefault = true;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['default_secret'];`,
                    // @formatter:on
                },
                {
                    No: 1419,
                    Id: '6',
                    // x-am-secret is not supported any more : whatever it holds, the default secret answers.
                    TestName: 'A removed x-am-secret header is ignored, the default secret answers',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            'common.secret',
                        ],
                    },
                    Headers: {
                        'x-am-secret': '5e15e53abd7bd91e480c9519GGGG',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([ST.g.apiSecret.keysParsedObj?.common?.secret ?? resp.data[0]]); expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    TestName: '7,8 for ticket 308',
                },
                {
                    No: 1420,
                    Id: '7',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1046']();`,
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
                        expect(resp.data.path).eql("/sysEx");
                        expect(resp.data.name).eql("sysEx");
                    `,
                    // @formatter:on
                },
                {
                    No: 1421,
                    Id: '8',
                    Doc: 'Y',
                    TestName: 'Get token system api',
                    Url: '/system-api/$admin_path/token',
                    Method: 'post',
                    Body: {
                        u: 'testApiUser',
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
                    Validate: `expect(resp.data.token).contains("eyJhbG");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['token_1'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 1422,
                    Id: '8A',
                    Doc: 'Y',
                    TestName: 'call external api from system api',
                    Url: '/system-api/$admin_path/call-external-api',
                    Body: {
                        url: '',
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.url = this.getUrlForCustomAPI('/sysEx');
                        body.headers['x-am-authorization'] = this.temp['token_1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.body.data.hello).eql('world');`,
                    // @formatter:on
                },
                {
                    TestName: '9,10,11 for test case 191',
                },
                {
                    No: 6486,
                    Id: '8Ax',
                    Doc: 'NA',
                    TestName: 'Update secret to isDefault:true',
                    Url: '/sites/secrets/$secret_id?select=_id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['common-1'];
                        finalUrl = finalUrl.replace('$secret_id', this.temp['common-1']._id);
                        body.user = ST.g.adminUser._id.toString();
                        body.isDefault = true;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['common-1']._id);`,
                    // @formatter:on
                },
                {
                    No: 1423,
                    Id: '10',
                    Doc: 'NA',
                    TestName: 'Get Secret key/keys with using default secret',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            'common.secret',
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0]).eql('password');`,
                    // @formatter:on
                },
                {
                    No: 6487,
                    Id: '10x',
                    Doc: 'NA',
                    TestName: 'Update secret to isDefault:false',
                    Url: '/sites/secrets/$secret_id?select=_id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['common-1'];
                        finalUrl = finalUrl.replace('$secret_id', this.temp['common-1']._id);
                        body.user = ST.g.adminUser._id.toString();
                        body.isDefault = false;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['common-1']._id);`,
                    // @formatter:on
                },
                {
                    TestName: '12,13,14 for test case 154 ticket 308',
                },
                {
                    No: 1424,
                    Id: '12',
                    Doc: 'NA',
                    TestName: 'Set Redis key',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'city',
                            value: 'SURAT',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1425,
                    Id: '13',
                    Doc: 'Y',
                    TestName: 'Remove above Redis key',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: {
                        keys: [
                            'city',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1426,
                    Id: '14',
                    Doc: 'NA',
                    TestName: 'Get Above Redis key',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'city',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([null]);`,
                    // @formatter:on
                },
                {
                    TestName: '15,16 for check Get encypt data system api ticket 308',
                },
                {
                    No: 1427,
                    Id: '15',
                    Doc: 'NA',
                    TestName: 'Set Redis key',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'surname',
                            value: 'KADIYA',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1428,
                    Id: '16',
                    Doc: 'Y',
                    TestName: 'Get encrypt data',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {
                            keys: [
                                'surname',
                            ],
                        },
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
                    Validate: `expect(resp.data).contains("U2FsdGVk");`,
                    // @formatter:on
                },
                {
                    TestName: '17 for Get token using system api ticket 308',
                },
                {
                    No: 1429,
                    Id: '17',
                    Doc: 'NA',
                    TestName: 'Get token system api',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'testApiUser',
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
                    Validate: `expect(resp.data.token).contains("eyJhbG");`,
                    // @formatter:on
                },
                {
                    TestName: '18,19,20 for Reset redis cache of database ticket 308',
                },
                {
                    No: 1430,
                    Id: '18',
                    Doc: 'NA',
                    TestName: 'Set Instance-api-setting enableCaching true',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1089']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_api_id_17'];`,
                    // @formatter:on
                },
                {
                    No: 1431,
                    Id: '19',
                    Doc: 'NA',
                    TestName: 'Get all products to set new cache',
                    Collection: 'products',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 1432,
                    Id: '20',
                    Doc: 'Y',
                    TestName: 'Remove cahce using system api reset databse cache',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
                    Body: {
                        instance: 'mongodb',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: '21,22,23 for Reset redis cache of custom APIs ticket 308',
                },
                {
                    No: 1433,
                    Id: '21',
                    Doc: 'NA',
                    TestName: 'Save Custom API with enableCaching true',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1090']();`,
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
                        expect(resp.data.path).eql("/enableCachingMethod");
                        expect(resp.data.name).eql("enableCachingMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1434,
                    Id: '22',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/enableCachingMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('world');`,
                    // @formatter:on
                },
                {
                    No: 1435,
                    Id: '23',
                    Doc: 'Y',
                    TestName: 'Reset redis cache custom apis',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    Body: {
                        name: 'enableCachingMethod',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(2);`,
                    // @formatter:on
                },
                {
                    TestName: '24,25,26 for Reset redis cache of System APIs ticket 308',
                },
                {
                    No: 1436,
                    Id: '24',
                    Doc: 'NA',
                    TestName: 'enableCaching in the Encypt data system api',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1091']();`,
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
                },
                {
                    No: 1437,
                    Id: '25',
                    Doc: 'NA',
                    TestName: 'Get encrypt data to set cache',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            'common.secret',
                        ],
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
                    No: 1438,
                    Id: '26',
                    Doc: 'NA',
                    TestName: 'Reset redis cache for system apis',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    Body: {
                        name: 'Get secret key-keys',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).gte(2);`,
                    // @formatter:on
                },
                {
                    TestName: '27 for Get table meta data using system API ticket 308',
                },
                {
                    No: 1439,
                    Id: '27',
                    Doc: 'Y',
                    TestName: 'Get table meta data',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'localhost',
                        database: 'inventory',
                        collection: 'customers',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.instance = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(1);`,
                    // @formatter:on
                },
                {
                    TestName: '28,29,30 for Activate utility class version system API ticket 308',
                },
                {
                    No: 1440,
                    Id: '28',
                    Doc: 'NA',
                    TestName: 'Save new Utility class with versions and active one of them activateVersion.utilityClass',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1092']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("VersionCheckMethodSystemApi");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['u_class_28'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1441,
                    Id: '29',
                    Doc: 'NA',
                    TestName: 'Change active version using system API',
                    Url: '/sites/utility-classes/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['u_class_28']._id);
                        body = this.temp['u_class_28'];
                        for (let item of body.versions) {
                            if (item.version === '1.0.1') item.isActive = true;
                            else item.isActive = false;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['u_class_28']._id);`,
                    // @formatter:on
                },
                {
                    No: 1442,
                    Id: '30',
                    Doc: 'NA',
                    TestName: 'Get all Utility classes to check above active version',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                            user: 1,
                            active: 1,
                            versions: 1,
                            utilityClassCode: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele) => {
                          if (ele.name === 'VersionCheckMethodSystemApi') {
                            ele.versions.forEach((res)=>{
                              if (res.name === 'v2') expect(res.isActive).true;
                            });
                          }
                        });
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['u_class_28'];`,
                    // @formatter:on
                },
                {
                    TestName: '31,32,33 for Activate custom api version system API ticket 308',
                },
                {
                    No: 1443,
                    Id: '31',
                    Doc: 'NA',
                    TestName: 'Save cutom api with versions',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1093']();`,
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
                        expect(resp.data.path).eql("/versionCustomApiMethod");
                        expect(resp.data.name).eql("versionCustomApiMethod");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['c_api_31'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1444,
                    Id: '32',
                    Doc: 'NA',
                    TestName: 'Change active version of above custom api',
                    Url: '/sites/functions/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1093']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['c_api_31']);
                        for (let item of body.versions) {
                            if (item.version === '1.0.0') item.isActive = true;
                            else item.isActive = false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1445,
                    Id: '33',
                    Doc: 'NA',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/versionCustomApiMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('Earth');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['c_api_31'];`,
                    // @formatter:on
                },
                {
                    TestName: '34,35,35 for Activate system api version system API ticket 308',
                },
                {
                    No: 1446,
                    Id: '34',
                    Doc: 'NA',
                    TestName: 'Save scheduler with versions',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1094']();`,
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
                        resp.data.versions.forEach((res) => {
                          if (res.name === 'v1') expect(res.isActive).true;
                        });
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['scheduler_34'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1447,
                    Id: '35',
                    Doc: 'NA',
                    TestName: 'Change active version of above scheduler',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['scheduler_34']._id);
                        body = this.temp['scheduler_34'];
                        for (let item of body.versions) {
                            if (item.version === '1.0.1') item.isActive = true;
                            else item.isActive = false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1448,
                    Id: '36',
                    Doc: 'NA',
                    TestName: 'Get scheduler to check above scheduler version change',
                    Url: '/sites/schedulers/$scheduler_id',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$scheduler_id', this.temp['scheduler_34']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.versions.forEach((res) => {
                          if (res.name === 'v2') expect(res.isActive).true;
                        });
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['scheduler_34'];`,
                    // @formatter:on
                },
                {
                    No: 1449,
                    Id: '37',
                    Doc: 'Y',
                    TestName: 'Set Multiple Redis key',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'name',
                            value: 'Bhavesh',
                        },
                        {
                            key: 'op',
                            value: '1234',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length > 0).true;`,
                    // @formatter:on
                },
                {
                    No: 1450,
                    Id: '38',
                    Doc: 'Y',
                    TestName: 'Get Above multiple Redis key',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'name',
                            'op',
                        ],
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
                        expect(resp.data[0]).eql('Bhavesh');
                        expect(resp.data[1]).eql('1234');
                    `,
                    // @formatter:on
                },
                {
                    No: 1451,
                    Id: '39',
                    Doc: 'y',
                    TestName: 'Remove above multiple Added Redis key',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: {
                        keys: [
                            'name',
                            'op',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).true;`,
                    // @formatter:on
                },
                {
                    No: 1452,
                    Id: '40',
                    Doc: 'Y',
                    TestName: 'Get Above multiple Redis key which are deleted',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'name',
                            'op',
                        ],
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
                        expect(resp.data[0]).eql(null);
                        expect(resp.data[1]).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '41,42,43,44,45,46,47,48 for 310',
                },
                {
                    No: 1453,
                    Id: '41',
                    Doc: 'Y',
                    TestName: 'Reset cahce DB of multiple collection at same time',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1114']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql(-1);
                        expect(resp.data[1]).gte(0);
                        expect(resp.errors[0].message).eql("Instance with name 'mysql_9' does not exist.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1454,
                    Id: '42',
                    Doc: 'Y',
                    TestName: 'Reset cahce of multiple custom APIs at same time',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1115']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql(-1);
                        expect(resp.data[1]).gte(0);
                        expect(resp.errors[0].message).eql("Unable to find custom API with name 'asdf'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1455,
                    Id: '43',
                    Doc: 'Y',
                    TestName: 'Reset cahce of multiple system APIs at same time',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1116']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql(-1);
                        expect(resp.data[1]).gte(0);
                        expect(resp.errors[0].message).eql("Unable to find system API with name 'asdf'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1456,
                    Id: '44',
                    Doc: 'Y',
                    TestName: 'Get multiple collections meta data at same time',
                    Url: '/system-api/$admin_path/get-table-meta',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1114']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql(null);
                        expect(resp.data[1].length).gt(1);
                        expect(resp.errors[0].message).eql("Please provide valid 'instance' field with type 'string'.");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '49,51,52….,95,96,97 for 333',
                },
                {
                    No: 1457,
                    Id: '49',
                    Doc: 'NA',
                    TestName: 'Create Scheduler Name sFirst',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1041']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("sFirst");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sFirstSchedulerId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1458,
                    Id: '51',
                    Doc: 'NA',
                    TestName: 'Create Scheduler Name sSecond',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1042']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("sSecond");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sSecondSchedulerId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1459,
                    Id: '56',
                    Doc: 'NA',
                    TestName: 'Create New Event for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eCheckInSysApi',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eCheckInSysApi");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['eventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1460,
                    Id: '57',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1043']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['eventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['eventId']);`,
                    // @formatter:on
                },
                {
                    No: 1461,
                    Id: '58',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'eCheckInSysApi',
                        executeListeners: [],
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
                    Validate: `
                        expect(resp.data.executeListeners[0]).eql("eChkGetList");
                        expect(resp.data.executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data.executeListeners[2]).eql("eChkDelList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1462,
                    Id: '59',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eCheckInSysApi',
                            executeListeners: [],
                        },
                        {
                            name: 'eCheckInSysApi',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1463,
                    Id: '60',
                    Doc: 'NA',
                    TestName: 'Create New Event for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eCInSysApiFirst',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eCInSysApiFirst");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['eventIdFirst'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1464,
                    Id: '61',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['eventIdFirst']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['eventIdFirst']);`,
                    // @formatter:on
                },
                {
                    No: 1465,
                    Id: '62',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eCheckInSysApi',
                            executeListeners: [],
                        },
                        {
                            name: 'eCInSysApiFirst',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1466,
                    Id: '63',
                    Doc: 'NA',
                    TestName: 'Create New Event In MySql for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCheckMySql',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCheckMySql");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mySqlEventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1467,
                    Id: '64',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above MySql Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['mySqlEventId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].versions[0].apiCodeStr = body.eventListeners[0].versions[0].apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[1].apiCodeStr = body.eventListeners[1].apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[1].versions[0].apiCodeStr = body.eventListeners[1].versions[0].apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[2].apiCodeStr = body.eventListeners[2].apiCodeStr.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['mySqlEventId']);`,
                    // @formatter:on
                },
                {
                    No: 1468,
                    Id: '65',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'eventCheckMySql',
                        executeListeners: [],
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
                    Validate: `
                        expect(resp.data.executeListeners[0]).eql("eChkGetList");
                        expect(resp.data.executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data.executeListeners[2]).eql("eChkDelList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1469,
                    Id: '66',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckMySql',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCheckMySql',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1470,
                    Id: '67',
                    Doc: 'NA',
                    TestName: 'Create another New Event In MySql for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCMySqlFirst',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCMySqlFirst");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mySqlEventIdFirst'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1471,
                    Id: '68',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1046']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['mySqlEventIdFirst']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['mySqlEventIdFirst']);`,
                    // @formatter:on
                },
                {
                    No: 1472,
                    Id: '69',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckMySql',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCMySqlFirst',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1480,
                    Id: '77',
                    Doc: 'NA',
                    TestName: 'Create New Event In Mariadb for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCheckMariaDb',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCheckMariaDb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mariaDbEventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1481,
                    Id: '78',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Mariadb Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['mariaDbEventId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[0].versions[0].apiCodeStr = body.eventListeners[0].versions[0].apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[1].apiCodeStr = body.eventListeners[1].apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[1].versions[0].apiCodeStr = body.eventListeners[1].versions[0].apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[2].apiCodeStr = body.eventListeners[2].apiCodeStr.replace('$instance',"mariadb");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['mariaDbEventId']);`,
                    // @formatter:on
                },
                {
                    No: 1482,
                    Id: '79',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'eventCheckMariaDb',
                        executeListeners: [],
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
                    Validate: `
                        expect(resp.data.executeListeners[0]).eql("eChkGetList");
                        expect(resp.data.executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data.executeListeners[2]).eql("eChkDelList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1483,
                    Id: '80',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckMariaDb',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCheckMariaDb',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1484,
                    Id: '81',
                    Doc: 'NA',
                    TestName: 'Create another New Event In Mariadb for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCMariaDbFirst',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCMariaDbFirst");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mariaDbEventIdFirst'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1485,
                    Id: '82',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['mariaDbEventIdFirst']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mariadb");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['mariaDbEventIdFirst']);`,
                    // @formatter:on
                },
                {
                    No: 1486,
                    Id: '83',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckMariaDb',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCMariaDbFirst',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1487,
                    Id: '84',
                    Doc: 'NA',
                    TestName: 'Create New Event In PostgreSql for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCheckPostgreSql',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCheckPostgreSql");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['postgreSqlEventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1488,
                    Id: '85',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above PostgreSql Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['postgreSqlEventId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[0].versions[0].apiCodeStr = body.eventListeners[0].versions[0].apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[1].apiCodeStr = body.eventListeners[1].apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[1].versions[0].apiCodeStr = body.eventListeners[1].versions[0].apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[2].apiCodeStr = body.eventListeners[2].apiCodeStr.replace('$instance',"postgresql");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['postgreSqlEventId']);`,
                    // @formatter:on
                },
                {
                    No: 1489,
                    Id: '86',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'eventCheckPostgreSql',
                        executeListeners: [],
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
                    Validate: `
                        expect(resp.data.executeListeners[0]).eql("eChkGetList");
                        expect(resp.data.executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data.executeListeners[2]).eql("eChkDelList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1490,
                    Id: '87',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckPostgreSql',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCheckPostgreSql',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    No: 1491,
                    Id: '88',
                    Doc: 'NA',
                    TestName: 'Create another New Event In PostgreSql for Check In System APIs',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventCPostgreSqlFirst',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventCPostgreSqlFirst");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['postgreSqlEventIdFirst'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1492,
                    Id: '89',
                    Doc: 'NA',
                    TestName: 'Create Listners For Above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1052']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['postgreSqlEventIdFirst']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"postgresql");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['postgreSqlEventIdFirst']);`,
                    // @formatter:on
                },
                {
                    No: 1493,
                    Id: '90',
                    Doc: 'Y',
                    TestName: 'event Emit',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: [
                        {
                            name: 'eventCheckPostgreSql',
                            executeListeners: [],
                        },
                        {
                            name: 'eventCPostgreSqlFirst',
                            executeListeners: [
                                'eChkSaveList',
                            ],
                        },
                    ],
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
                    Validate: `
                        expect(resp.data[0].executeListeners[0]).eql("eChkGetList");
                        expect(resp.data[0].executeListeners[1]).eql("eChkSaveList");
                        expect(resp.data[0].executeListeners[2]).eql("eChkDelList");
                        expect(resp.data[1].executeListeners[0]).eql("eChkSaveList");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '98,99,100 for 348',
                },
                {
                    No: 1501,
                    Id: '98',
                    Doc: 'NA',
                    TestName: 'Encrypt Data System Settings',
                    Url: '/sites/system-api-settings',
                    Body: {
                        user: '',
                        sysApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let systemApi: T.ISystemApiSettingsTypes = {
                                enableCaching: false,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                                // No value = pick up authProviders from default secret
                                // Empty Array = Only AM authorization required because we are overriding default secret's authProviders
                                // authProviders: [],

                            };
                            module.exports = systemApi;
                        `,
                        apiId: 'ENCRYPT_DATA',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("ENCRYPT_DATA");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['encryptSysId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1502,
                    Id: '99',
                    Doc: 'NA',
                    TestName: 'Encrypt Data System Settings',
                    Url: '/sites/system-api-settings/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    Body: {
                        user: '',
                        sysApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let systemApi: T.ISystemApiSettingsTypes = {
                                enableCaching: false,
                                apiAccessType: T.EAPIAccessType.IS_PUBLIC,

                                // No value = pick up authProviders from default secret
                                // Empty Array = Only AM authorization required because we are overriding default secret's authProviders
                                // authProviders: [],

                            };
                            module.exports = systemApi;
                        `,
                        apiId: 'ENCRYPT_DATA',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['encryptSysId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.acknowledged).eql(true);

                    `,
                    // @formatter:on
                },
                {
                    No: 1503,
                    Id: '100',
                    Doc: 'NA',
                    TestName: 'Delete Encrypt Data System Settings',
                    Url: '/sites/system-api-settings/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['encryptSysId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("ENCRYPT_DATA");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['encryptSysId'];`,
                    // @formatter:on
                },
                {
                    TestName: '101,102,103,104 for ticket 308',
                },
                {
                    No: 1504,
                    Id: '101',
                    Doc: 'Y',
                    TestName: 'First Encrypt data',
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
                    PostHook: `this.temp['encrypt-data'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1505,
                    Id: '102',
                    Doc: 'Y',
                    TestName: 'Decrypt above data',
                    Url: '/system-api/$admin_path/decrypt-data',
                    Body: {
                        data: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data = this.temp['encrypt-data'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Bhavesh");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['encrypt-data'];`,
                    // @formatter:on
                },
                {
                    TestName: '102A, 102B for ticket 391',
                },
                {
                    No: 1506,
                    Id: '102A',
                    Doc: 'NA',
                    TestName: 'Decrypt data, Negative test, give empty data',
                    Url: '/system-api/$admin_path/decrypt-data',
                    Body: {
                        data: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['encrypt-data'];`,
                    // @formatter:on
                },
                {
                    No: 1507,
                    Id: '102B',
                    Doc: 'NA',
                    TestName: 'Decrypt data, Negative test, give empty object in body',
                    Url: '/system-api/$admin_path/decrypt-data',
                    Body: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide [data] value as string in sys.system.decryptData.");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['encrypt-data'];`,
                    // @formatter:on
                },
                {
                    No: 1508,
                    Id: '103',
                    Doc: 'Y',
                    TestName: 'Create hash',
                    Url: '/system-api/$admin_path/hash-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data = this.temp['encrypt-data'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hash-data'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1509,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'Create same hash like above and check both are same or not',
                    Url: '/system-api/$admin_path/hash-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data = this.temp['encrypt-data'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(this.temp['hash-data'] );`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['hash-data'];`,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 369',
                },
                {
                    TestName: 'isValidDataForTable isValidDataForCustomAPI For all above System APIs write test case in file "34_OTHERS_ALL_DB >> COMMON"',
                },
                {
                    TestName: 'for ticket 485',
                },
                {
                    No: 1510,
                    Id: '105',
                    TestName: 'Save the Encypt data system api settings',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("ENCRYPT_DATA");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['encryptDataId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1511,
                    Id: '106',
                    TestName: 'Set pre hook and post hook in Encrypt data system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5060']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hookId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1512,
                    Id: '107',
                    TestName: 'Delete above added system API settings',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['encryptDataId']);`,
                    // @formatter:on
                },
                {
                    No: 1513,
                    Id: '108',
                    TestName: 'Get all system api list to check encrypt data API\'s Pre/Post hooks available after delete System API setting',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let obj =_.find(resp.data, o=>o.id === "ENCRYPT_DATA");
                        expect(obj.codeVersions[0].preHooks.length).eql(1);
                        expect(obj.codeVersions[0].postHooks.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1514,
                    Id: '109',
                    TestName: 'empty above added system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks/$id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5060']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$id', this.temp['hookId']);
                        body.preHooks = [];
                        body.postHooks = [];
                    `,
                    // @formatter:on
                },
                {
                    No: 1515,
                    Id: '110',
                    TestName: 'delete above hook',
                    Url: '/sites/system-api-hooks/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['hookId']);`,
                    // @formatter:on
                },
                {
                    TestName: '111 to 121 for ticket 572',
                },
                {
                    No: 1516,
                    Id: '111',
                    TestName: 'Create Pre hook, with return String',
                    Url: '/sites/system-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks[0].hookCode=body.preHooks[0].hookCode.replace("$value","ABC");
                        body.apiId = "ENCRYPT_DATA";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-102-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1517,
                    Id: '112',
                    TestName: 'Call and we got return String value from Pre_hook',
                    Url: '/system-api/$admin_path/encrypt-data',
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
                    No: 1518,
                    Id: '113',
                    TestName: 'Update Pre hook in Schema_Get_All, with return null',
                    Url: '/sites/system-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks[0].hookCode=body.preHooks[0].hookCode.replace("$value",null);
                        finalUrl = finalUrl + this.temp['common-102-id'];
                        body.apiId = "ENCRYPT_DATA";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1519,
                    Id: '114',
                    TestName: 'Call and we got return null value from Pre_hook',
                    Url: '/system-api/$admin_path/encrypt-data',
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
                    No: 1520,
                    Id: '115',
                    TestName: 'update Post hook in, with return String',
                    Url: '/sites/system-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5087']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.postHooks[0].hookCode=body.postHooks[0].hookCode.replace("$value","ABC");
                        finalUrl = finalUrl + this.temp['common-102-id'];
                        body.apiId = "ENCRYPT_DATA";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1521,
                    Id: '116',
                    TestName: 'Call and we got return String value from Post_hook',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 1522,
                    Id: '117',
                    TestName: 'Update Post hook in, with return null',
                    Url: '/sites/system-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5087']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.postHooks[0].hookCode=body.postHooks[0].hookCode.replace("$value",null);
                        finalUrl = finalUrl + this.temp['common-102-id'];
                        body.apiId = "ENCRYPT_DATA";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1523,
                    Id: '118',
                    TestName: 'Call and we got return null value from Post_hook',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 1524,
                    Id: '119',
                    TestName: 'Update Post hook in, with set return in Pre and Post hooks. Post hook override Pre hook and original response',
                    Url: '/sites/system-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5087']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks = body.postHooks;
                        body.postHooks[0].hookCode=body.postHooks[0].hookCode.replace("$value","Override response from Post Hook");
                        finalUrl = finalUrl + this.temp['common-102-id'];
                        body.apiId = "ENCRYPT_DATA";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.postHooks.length).eql(1);
                        expect(resp.data.preHooks.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1525,
                    Id: '120',
                    TestName: 'Call and we got return Post hook string',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                    Validate: `expect(resp.data).eql('Override response from Post Hook');`,
                    // @formatter:on
                },
                {
                    No: 1526,
                    Id: '121',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-102-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '122 to 140 for ticket 538',
                },
                {
                    No: 1527,
                    Id: '122',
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
                    No: 1528,
                    Id: '123',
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
                    No: 1529,
                    Id: '124',
                    TestName: 'Create Pre/Post hook, with return g.req.auth',
                    Url: '/sites/system-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-124'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1530,
                    Id: '125',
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
                    No: 1531,
                    Id: '126',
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
                    No: 1532,
                    Id: '127',
                    TestName: 'Call Encrypt data and we got error x-am-user-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                    Validate: `expect(resp.errors[0].message).eql("You are not authorized to access this API.");`,
                    // @formatter:on
                },
                {
                    No: 1533,
                    Id: '127',
                    TestName: 'Call Encrypt data and we got error x-aws-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("You are not authorized to access this API.");`,
                    // @formatter:on
                },
                {
                    No: 1534,
                    Id: '128',
                    TestName: 'Call Encrypt data and we got error x-google-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("You are not authorized to access this API.");`,
                    // @formatter:on
                },
                {
                    No: 1535,
                    Id: '129',
                    TestName: 'Call Encrypt data and we got error x-azure-authorization',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("You are not authorized to access this API.");`,
                    // @formatter:on
                },
                {
                    No: 1536,
                    Id: '130',
                    TestName: 'Before below case run we need to add encrypt-data system API setting',
                    Url: '/sites/system-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6068']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: 1,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['enc-133'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1537,
                    Id: '130',
                    TestName: 'Call Encrypt data and we provide all authorization and got the result from the Pre/Post hook',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: {},
                    },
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
                    No: 1538,
                    Id: '131',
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
                    No: 1539,
                    Id: '132',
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
                    No: 1540,
                    Id: '139',
                    TestName: 'Delete above system API setting',
                    Url: '/sites/system-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['enc-133'];`,
                    // @formatter:on
                },
                {
                    No: 1541,
                    Id: '140',
                    TestName: 'Delete hooks of Encrypt system API',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-124'];`,
                    // @formatter:on
                },
                {
                    TestName: '141 to 143 for ticket 529',
                },
                {
                    No: 1542,
                    Id: '141',
                    TestName: 'Create Pre/Post hook, with return g.sys.system.getSecret()',
                    Url: '/sites/system-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.preHooks.length).eql(1);
                        expect(resp.data.postHooks.length).eql(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-141'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 1543,
                    Id: '142',
                    TestName: 'Call Encrypt data and',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    Headers: {
                        'x-am-run-in-sandbox': 1,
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
                    Validate: `
                        expect(resp.data.preHook).eql('customers_token');
                        expect(resp.data.postHook).eql('AES');
                        expect(resp.data.output.length).gte(1);
                        expect(resp.data.other).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 1544,
                    Id: '143',
                    TestName: 'Delete hooks of Encrypt system API',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-141'];`,
                    // @formatter:on
                },
                {
                    TestName: '144 to 149 for ticket 515',
                },
                {
                    No: 1545,
                    Id: '144',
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
                    No: 1546,
                    Id: '145',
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
                    No: 1547,
                    Id: '146',
                    TestName: 'Create new secret and remove encryptionAlgorithmFETransfer',
                    Url: '/sites/secrets',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5007']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        let newBody = body;
                        body = {}; body.isDefault = true; body.name = 'OneTwoKaFour';
                        body.user = ST.g.adminUser._id;
                        body.keysCode = newBody;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['OneTwoKaFour-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1548,
                    Id: '147',
                    TestName: 'Encrypt data using system API. It will use \'encryptionAlgorithmFETransfer:AES\' method to encrypt which is provided in the secret',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'BHAVESH',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                        'x-azure-authorization': 'abcd_6666666666',
                        'x-am-run-in-sandbox': 1,
                    },
                    StatusCode: 400,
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
                    Validate: `
                        let obj = _.find(resp.errors, o=>(o.message).includes("'common.encryptionAlgorithmFETransfer"));
                        expect(obj.type).eql("invalidValue");
                        expect(obj.message).contains("You can provide its value in 'common.encryptionAlgorithm' & 'common.encryptionAlgorithmFETransfer' key.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1549,
                    Id: '148',
                    TestName: 'Make \'OneTwoKaFour\' un-default,',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    Body: {
                        isDefault: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['OneTwoKaFour-id']);`,
                    // @formatter:on
                },
                {
                    No: 1550,
                    Id: '149',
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
                    TestName: '150 to 157 for ticket 598',
                },
                {
                    No: 1551,
                    Id: '150',
                    TestName: 'Create custom API that will check encrypt and decrypt data with manually given algorithm and secret',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("manuallyGivenAlgo");`,
                    // @formatter:on
                },
                {
                    No: 1552,
                    Id: '151',
                    TestName: 'Use custom api',
                    Url: '/custom-api/$admin_path/manuallyGivenAlgo',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("Bhavesh");`,
                    // @formatter:on
                },
                {
                    No: 1553,
                    Id: '152',
                    TestName: 'Provide wrong name of alogrithm',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("manuallyWrongGivenAlgo");`,
                    // @formatter:on
                },
                {
                    No: 1554,
                    Id: '153',
                    TestName: 'Use custom api',
                    Url: '/custom-api/$admin_path/manuallyWrongGivenAlgo',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql("must be equal to one of the allowed values");
                        expect(resp.errors[0].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 1555,
                    Id: '154',
                    TestName: 'Provide different alogrithm for encrypt and decrypt',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("differentAlgo");`,
                    // @formatter:on
                },
                {
                    No: 1556,
                    Id: '155',
                    TestName: 'Use custom api',
                    Url: '/custom-api/$admin_path/differentAlgo',
                    // No StatusCode / Success : an RC4 cipher text read as AES gives random bytes (its salt is random),
                    // so the outcome is random too. Mostly an empty text (null), about 1 time in 40 bytes that are not
                    // UTF-8 (the decryption error), about 1 time in 250 a few random characters. Never the text itself.
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (resp.success) {
                            expect(resp.httpStatus).eql(200);
                            expect(resp.data).not.eql('Bhavesh');
                        } else {
                            expect(resp.httpStatus).eql(500);
                            expect(resp.errors[0].message).eql("Unable to perform 'decryption' operation.");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1557,
                    Id: '156',
                    TestName: 'Provide different Secret-key-value for encrypt and decrypt',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("differentKey");`,
                    // @formatter:on
                },
                {
                    No: 1558,
                    Id: '157',
                    TestName: 'Use custom api',
                    Url: '/custom-api/$admin_path/differentKey',
                    // No StatusCode / Success : decrypting with another key gives random bytes (the salt is random). Mostly
                    // they are not UTF-8 (the decryption error), about 1 time in 60 a few random characters. Never the text itself.
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (resp.success) {
                            expect(resp.httpStatus).eql(200);
                            expect(resp.data).not.eql('Bhavesh');
                        } else {
                            expect(resp.httpStatus).eql(500);
                            expect(resp.errors[0].message).eql("Unable to perform 'decryption' operation.");
                        }
                    `,
                    // @formatter:on
                },
                {
                    TestName: '158 to 161 Call external API',
                },
                {
                    No: 1559,
                    Id: '158',
                    TestName: 'Use call external API with type: sequential, parallel',
                    Url: '/system-api/$admin_path/call-external-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7013']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body[0].data[0].headers['x-am-authorization'] = this.temp['token_1'];
                        body[0].data[1].headers['x-am-authorization'] = this.temp['token_1'];
                        body[0].data[2].headers['x-am-authorization'] = this.temp['token_1'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1560,
                    Id: '159',
                    TestName: 'Get all cities to check above saved data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('customers', 'cities');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.city_name==="Cuttack")).id).eql(7777);`,
                    // @formatter:on
                },
                {
                    No: 1561,
                    Id: '160',
                    TestName: 'Get all states to check above saved data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('customers', 'states');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.state_name==="Odisha")).id).eql(8888);`,
                    // @formatter:on
                },
                {
                    No: 1562,
                    Id: '161',
                    TestName: 'Get all countries to check above saved data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('customers', 'countries');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.country_name==="FINLAND")).id).eql(9999);`,
                    // @formatter:on
                },
                {
                    TestName: '162,163 for ticket 710',
                },
                {
                    No: 1563,
                    Id: '162',
                    TestName: 'Save new secret',
                    Url: '/sites/secrets',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7058']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        let newBody = body;
                        body = {};
                        body.name = 'notDefault';
                        body.user = ST.g.adminUser._id;
                        body.isDefault = null;
                        body.keysCode = newBody;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['id_secret'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1564,
                    Id: '163',
                    // x-am-secret is not supported any more : the key exists in the secret it names only, and the default secret answers.
                    TestName: 'getSecret System API reads the default secret, the removed x-am-secret header naming another secret is ignored.',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: 'common.Bhavesh',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        test.Headers = { ...(test.Headers || {}), 'x-am-secret': this.temp['id_secret'] };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    TestName: '164 to 173 : refresh of a DB user token when its token generator has a passwordChangedAtColumn and a fields generator',
                },
                {
                    No: 1565,
                    Id: '164',
                    TestName: 'Save a customer to get tokens for',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        customer_id: 9164,
                        first_name: 'PCA_ALICE',
                        last_name: 'PCA_PASSWORD',
                        phone: 9164916491,
                        last_update: '2026-01-01T00:00:00.000Z',
                        pincode: 916491,
                        shipping_id: 1,
                    },
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 1566,
                    Id: '165',
                    TestName: 'Create a token generator with passwordChangedAtColumn and a fields generator',
                    Url: '/sites/token-generators',
                    Body: {
                        name: 'customers_pca_token',
                        generatorType: 'DB_TOKEN_GENERATOR',
                        dbTokenGeneratorCode: "import * as T from 'types';\nlet dbTokenGenerator: T.IAuthTokenAMDB = {\n    name: 'customers_pca_token',\n    instance: 'mongodb',\n    database: 'inventory',\n    collection: 'customers',\n    usernameColumn: 'first_name',\n    passwordColumn: 'last_name',\n    passwordChangedAtColumn: 'last_update',\n    select: 'pincode',\n    expiresInSeconds: 259200,\n    runOnNativeProcess: false,\n};\nmodule.exports = dbTokenGenerator;",
                        dbTokenGeneratorJS: '',
                        fieldsGeneratorFunCode: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    const user = g.req.body;\n    return { greeting: 'Hello ' + user.first_name, pincode: user.pincode };\n}\nmodule.exports = main;",
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['pca_generator_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1567,
                    Id: '166',
                    TestName: 'Get token : the password changed at value is in it, the password is not, the fields generator got the user',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_token',
                        u: 'PCA_ALICE',
                        p: 'PCA_PASSWORD',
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
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.first_name).eql('PCA_ALICE');
                        expect(payload.last_name).eql(undefined);
                        expect(payload.last_update).eql('2026-01-01T00:00:00.000Z');
                        expect(payload.tokenData).eql({ greeting: 'Hello PCA_ALICE', pincode: 916491 });
                        expect(resp.data.refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['pca_refresh_token'] = resp.data.refresh_token;`,
                    // @formatter:on
                },
                {
                    No: 1568,
                    Id: '167',
                    TestName: 'Get new tokens with the refresh_token : the fields generator got the user again',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['pca_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.first_name).eql('PCA_ALICE');
                        expect(payload.last_name).eql(undefined);
                        expect(payload.tokenData).eql({ greeting: 'Hello PCA_ALICE', pincode: 916491 });
                        expect(resp.data.refresh_token.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1569,
                    Id: '168',
                    TestName: 'Change last_update of the customer, like a password change does',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: 'PCA_ALICE',
                        },
                        updateData: {
                            last_update: '2026-09-27T10:00:00.000Z',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1570,
                    Id: '169',
                    TestName: 'The refresh_token made before that change gives no token',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['pca_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1571,
                    Id: '170',
                    TestName: 'Put last_update of the customer back to the value of the token',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: 'PCA_ALICE',
                        },
                        updateData: {
                            last_update: '2026-01-01T00:00:00.000Z',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1572,
                    Id: '171',
                    TestName: 'The same refresh_token gives tokens again',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['pca_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1573,
                    Id: '172',
                    TestName: 'Delete the token generator created above',
                    Url: '/sites/token-generators/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['pca_generator_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['pca_generator_id'];
                        delete this.temp['pca_refresh_token'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1574,
                    Id: '173',
                    TestName: 'Delete the customer saved above',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_name: 'PCA_ALICE',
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
                    TestName: '173A to 173M : a DB user token made while the passwordChangedAtColumn of its user is empty ends with the first change of the password',
                },
                {
                    No: 1575,
                    Id: '173A',
                    TestName: 'Save a customer whose last_update is empty : its password never changed',
                    Url: '$url',
                    Body: {
                        customer_id: 9173,
                        first_name: 'PCA_EMPTY',
                        last_name: 'PCA_PASSWORD',
                        phone: 9173917391,
                        last_update: null,
                        pincode: 917391,
                        shipping_id: 1,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$url', '/gen/' + ST.g.adminUser.apiPath + '/' + ST.g.instances.mongodb.name + '/inventory/customers/save-single-or-multiple');`,
                    // @formatter:on
                },
                {
                    No: 1576,
                    Id: '173B',
                    TestName: 'Create a token generator with passwordChangedAtColumn',
                    Url: '/sites/token-generators',
                    Body: {
                        name: 'customers_pca_empty_token',
                        generatorType: 'DB_TOKEN_GENERATOR',
                        dbTokenGeneratorCode: "import * as T from 'types';\nlet dbTokenGenerator: T.IAuthTokenAMDB = {\n    name: 'customers_pca_empty_token',\n    instance: 'mongodb',\n    database: 'inventory',\n    collection: 'customers',\n    usernameColumn: 'first_name',\n    passwordColumn: 'last_name',\n    passwordChangedAtColumn: 'last_update',\n    expiresInSeconds: 259200,\n    runOnNativeProcess: false,\n};\nmodule.exports = dbTokenGenerator;",
                        dbTokenGeneratorJS: '',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['pca_empty_generator_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1577,
                    Id: '173C',
                    TestName: 'Get all of the cities table needs a token of that generator',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instanceName: '',
                        databaseName: 'inventory',
                        collectionName: 'cities',
                        apiId: 'SCHEMA_GET_ALL',
                        instanceApiSettingCode: "import * as T from 'types';\nlet instanceApiSetting: T.IInstanceApiSettingsTypes = {\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['customers_pca_empty_token'],\n};\nmodule.exports = instanceApiSetting;",
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['pca_empty_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1578,
                    Id: '173D',
                    TestName: 'Get token : it carries no password and no moment, the column of its user is empty',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_empty_token',
                        u: 'PCA_EMPTY',
                        p: 'PCA_PASSWORD',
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
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.first_name).eql('PCA_EMPTY');
                        expect(payload.last_name).eql(undefined);
                        expect(payload.last_update === null || payload.last_update === undefined).eql(true);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['pca_empty_token'] = resp.data.token;
                        this.temp['pca_empty_refresh_token'] = resp.data.refresh_token;
                    `,
                    // @formatter:on
                },
                {
                    No: 1579,
                    Id: '173E',
                    TestName: 'Get all cities with that token, while the column is empty',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['pca_empty_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1580,
                    Id: '173F',
                    TestName: 'Change the password of the customer for the first time : last_update gets its first value',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: 'PCA_EMPTY',
                        },
                        updateData: {
                            last_name: 'PCA_NEW_PASSWORD',
                            last_update: '2026-09-27T10:00:00.000Z',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1581,
                    Id: '173G',
                    TestName: 'The token made before that change is refused',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['pca_empty_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Token user not found in 'mongodb' -> 'inventory' -> 'customers'.");`,
                    // @formatter:on
                },
                {
                    No: 1582,
                    Id: '173H',
                    TestName: 'The refresh_token made before that change gives no token',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_empty_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['pca_empty_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1583,
                    Id: '173I',
                    TestName: 'Get token with the new password : it carries the moment of the change',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_pca_empty_token',
                        u: 'PCA_EMPTY',
                        p: 'PCA_NEW_PASSWORD',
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
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.last_update).eql('2026-09-27T10:00:00.000Z');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['pca_empty_token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 1584,
                    Id: '173J',
                    TestName: 'Get all cities with the token of that login',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['pca_empty_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1585,
                    Id: '173K',
                    TestName: 'Delete the setting of get all of the cities table',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['pca_empty_setting_id']);`,
                    // @formatter:on
                },
                {
                    No: 1586,
                    Id: '173L',
                    TestName: 'Delete the token generator created above',
                    Url: '/sites/token-generators/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['pca_empty_generator_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['pca_empty_generator_id'];
                        delete this.temp['pca_empty_setting_id'];
                        delete this.temp['pca_empty_token'];
                        delete this.temp['pca_empty_refresh_token'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1587,
                    Id: '173M',
                    TestName: 'Delete the customer saved above',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_name: 'PCA_EMPTY',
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
                    TestName: '174 to 187 : DB user token of a users table whose password column is hashed, without passwordChangedAtColumn',
                },
                {
                    No: 1588,
                    Id: '174',
                    TestName: 'Hash the password column of the users table',
                    Url: '/sites/schemas/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp['users_schema_query'] = async () => (await this.commonSitesApiServiceCall('POST', this.getUrlFromUrlProperty('/sites/schemas/query'), undefined, undefined, undefined, {
                            find: { instanceName: ST.g.instances.mongodb.name, databaseName: 'inventory', collectionName: 'users', user: ST.g.adminUser._id },
                            limit: 1,
                        }, undefined, undefined, false, true))[0];
                        body = await this.temp['users_schema_query']();
                        this.temp['users_schema_properties'] = JSON.parse(JSON.stringify(body.properties));

                        // A save makes the properties again from the code of the schema, then applies the overrides of the
                        // request : they keep every property as it is, the password column gets hashing instead of encryption.
                        body.overrides = Object.keys(body.properties).map(path => ({ path, value: body.properties[path] }));
                        body.overrides.find(o => o.path === 'password').value = { ...body.properties.password, conversions: { hashing: true } };
                        finalUrl = finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const schema = await this.temp['users_schema_query']();
                        expect(schema.properties.password.conversions).eql({ hashing: true });
                        expect(schema.properties.user_name).eql(this.temp['users_schema_properties'].user_name);
                    `,
                    // @formatter:on
                },
                {
                    No: 1589,
                    Id: '175',
                    TestName: 'Save a user : the table keeps the hash of its password',
                    Collection: 'users',
                    Params: '/save-single-or-multiple',
                    Body: {
                        user_name: 'HASH_ALICE',
                        password: 'HASH_PASSWORD',
                    },
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 1590,
                    Id: '176',
                    TestName: 'Create a token generator on the users table, without passwordChangedAtColumn',
                    Url: '/sites/token-generators',
                    Body: {
                        name: 'users_hash_token',
                        generatorType: 'DB_TOKEN_GENERATOR',
                        dbTokenGeneratorCode: "import * as T from 'types';\nlet dbTokenGenerator: T.IAuthTokenAMDB = {\n    name: 'users_hash_token',\n    instance: 'mongodb',\n    database: 'inventory',\n    collection: 'users',\n    usernameColumn: 'user_name',\n    passwordColumn: 'password',\n    expiresInSeconds: 259200,\n    runOnNativeProcess: false,\n};\nmodule.exports = dbTokenGenerator;",
                        dbTokenGeneratorJS: '',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hash_generator_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1591,
                    Id: '177',
                    TestName: 'Get all of the users table needs a token of that generator',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instanceName: '',
                        databaseName: 'inventory',
                        collectionName: 'users',
                        apiId: 'SCHEMA_GET_ALL',
                        instanceApiSettingCode: "import * as T from 'types';\nlet instanceApiSetting: T.IInstanceApiSettingsTypes = {\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['users_hash_token'],\n};\nmodule.exports = instanceApiSetting;",
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hash_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1592,
                    Id: '178',
                    TestName: 'Get token : it holds a fingerprint of the stored password, not its hash',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'users_hash_token',
                        u: 'HASH_ALICE',
                        p: 'HASH_PASSWORD',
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
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.user_name).eql('HASH_ALICE');
                        expect(payload.password).to.match(/^amfp1:[0-9a-f]{64}$/);
                        expect(JSON.stringify(payload)).not.contain(require('crypto').createHmac('sha256', 'my-nonce').update('HASH_PASSWORD').digest('hex'));
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['hash_token'] = resp.data.token;
                        this.temp['hash_refresh_token'] = resp.data.refresh_token;
                    `,
                    // @formatter:on
                },
                {
                    No: 1593,
                    Id: '179',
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
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['hash_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o => o.user_name === 'HASH_ALICE').password.length).eql(64);`,
                    // @formatter:on
                },
                {
                    No: 1594,
                    Id: '180',
                    TestName: 'Get new tokens with the refresh_token',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'users_hash_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['hash_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1595,
                    Id: '181',
                    TestName: 'Change the password of the user',
                    Collection: 'users',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            user_name: 'HASH_ALICE',
                        },
                        updateData: {
                            password: 'NEW_HASH_PASSWORD',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1596,
                    Id: '182',
                    TestName: 'The token made before that change is refused',
                    Collection: 'users',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['hash_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Token user not found in 'mongodb' -> 'inventory' -> 'users'.");`,
                    // @formatter:on
                },
                {
                    No: 1597,
                    Id: '183',
                    TestName: 'The refresh_token made before that change gives no token',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'users_hash_token',
                        refresh_token: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.refresh_token = this.temp['hash_refresh_token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1598,
                    Id: '184',
                    TestName: 'Delete the setting of get all of the users table',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['hash_setting_id']);`,
                    // @formatter:on
                },
                {
                    No: 1599,
                    Id: '185',
                    TestName: 'Delete the token generator created above',
                    Url: '/sites/token-generators/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['hash_generator_id']);`,
                    // @formatter:on
                },
                {
                    No: 1600,
                    Id: '186',
                    TestName: 'Delete the user saved above',
                    Collection: 'users',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            user_name: 'HASH_ALICE',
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
                    No: 1601,
                    Id: '187',
                    TestName: 'Put the password column of the users table back as it was',
                    Url: '/sites/schemas/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = await this.temp['users_schema_query']();
                        body.overrides = Object.keys(this.temp['users_schema_properties']).map(path => ({ path, value: this.temp['users_schema_properties'][path] }));
                        finalUrl = finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const schema = await this.temp['users_schema_query']();
                        expect(schema.properties).eql(this.temp['users_schema_properties']);
                        expect(schema.properties.password.conversions).eql({ encryption: true });
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['users_schema_query'];
                        delete this.temp['users_schema_properties'];
                        delete this.temp['hash_generator_id'];
                        delete this.temp['hash_setting_id'];
                        delete this.temp['hash_token'];
                        delete this.temp['hash_refresh_token'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '188 to 206 : root setting "Allow API Maker User\'s Token Across Admin Users" for the token of a database user',
                },
                {
                    No: 1602,
                    Id: '188',
                    TestName: 'Read the root setting, to put it back at the end',
                    Url: '/sites/root-user-settings/get-root-user-settings',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_setting_before'] = !!resp.data.allowApiUserTokenAcrossAdminUsers;`,
                    // @formatter:on
                },
                {
                    No: 1603,
                    Id: '189',
                    TestName: 'Save a customer to sign in with',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        customer_id: 9188,
                        first_name: 'ACROSS_ALICE',
                        last_name: 'ACROSS_PASSWORD',
                        phone: 9188918891,
                        last_update: '2026-01-01T00:00:00.000Z',
                        pincode: 918891,
                        shipping_id: 1,
                    },
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 1604,
                    Id: '190',
                    TestName: 'The second admin user gets the same MongoDB instance',
                    Url: '/sites/instances',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = S.resolveJson5(ST.json.test_instances).filter(o => o.name === ST.g.instances.mongodb.name);
                        for (const instance of body) instance.user = ST.g.adminUserJohn._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_instance_id'] = resp.data[0]._id;`,
                    // @formatter:on
                },
                {
                    No: 1605,
                    Id: '191',
                    TestName: 'The second admin user gets a token generator of the same name, on the same users table',
                    Url: '/sites/token-generators',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = S.resolveJson5(ST.json.test_db_token_generators).find(o => o.name === 'customers_token');
                        body.user = ST.g.adminUserJohn._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('customers_token');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_generator_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1606,
                    Id: '192',
                    TestName: 'Get all of the cities table of the first admin user needs a token of its token generator \'customers_token\'',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instanceName: '',
                        databaseName: 'inventory',
                        collectionName: 'cities',
                        apiId: 'SCHEMA_GET_ALL',
                        instanceApiSettingCode: "import * as T from 'types';\nlet instanceApiSetting: T.IInstanceApiSettingsTypes = {\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['customers_token'],\n};\nmodule.exports = instanceApiSetting;",
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1607,
                    Id: '193',
                    TestName: 'Sign in at the second admin user : the token names that admin user',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_token',
                        u: 'ACROSS_ALICE',
                        p: 'ACROSS_PASSWORD',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.first_name).eql('ACROSS_ALICE');
                        expect(payload.__amTokenGenerator).eql('customers_token');
                        expect(payload.__amAdminUserId).eql(ST.g.adminUserJohn._id.toString());
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 1608,
                    Id: '194',
                    TestName: 'Turn the root setting off',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        allowApiUserTokenAcrossAdminUsers: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.allowApiUserTokenAcrossAdminUsers = false;`,
                    // @formatter:on
                },
                {
                    No: 1609,
                    Id: '195',
                    TestName: 'Root setting off : the token of the second admin user is refused by the first one',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    RetryTillMillis: 5000, // the root setting reaches every process a moment after it is saved.
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['across_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Invalid token provided in 'x-am-user-authorization' header.");`,
                    // @formatter:on
                },
                {
                    No: 1610,
                    Id: '196',
                    TestName: 'Turn the root setting on',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        allowApiUserTokenAcrossAdminUsers: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.allowApiUserTokenAcrossAdminUsers = true;`,
                    // @formatter:on
                },
                {
                    No: 1611,
                    Id: '197',
                    TestName: 'Root setting on : the token is accepted, both users tables keep the same password for that customer',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    RetryTillMillis: 5000, // the root setting reaches every process a moment after it is saved.
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['across_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1612,
                    Id: '198',
                    TestName: 'Change the password of that customer',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: 'ACROSS_ALICE',
                        },
                        updateData: {
                            last_name: 'ACROSS_NEW_PASSWORD',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1613,
                    Id: '199',
                    TestName: 'The token made before that change is refused',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['across_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Token user not found in 'mongodb' -> 'inventory' -> 'customers'.");`,
                    // @formatter:on
                },
                {
                    No: 1614,
                    Id: '200',
                    TestName: 'Sign in at the second admin user with the new password',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_token',
                        u: 'ACROSS_ALICE',
                        p: 'ACROSS_NEW_PASSWORD',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        const payload = JSON.parse(Buffer.from(resp.data.token.split('.')[1], 'base64').toString());
                        expect(payload.first_name).eql('ACROSS_ALICE');
                        expect(payload.__amTokenGenerator).eql('customers_token');
                        expect(payload.__amAdminUserId).eql(ST.g.adminUserJohn._id.toString());
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['across_token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 1615,
                    Id: '201',
                    TestName: 'The token of that login is accepted',
                    Collection: 'cities',
                    Method: 'get',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['across_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1616,
                    Id: '202',
                    TestName: 'Put the root setting back as it was',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        allowApiUserTokenAcrossAdminUsers: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.allowApiUserTokenAcrossAdminUsers = this.temp['across_setting_before'];`,
                    // @formatter:on
                },
                {
                    No: 1617,
                    Id: '203',
                    TestName: 'Delete the setting of get all of the cities table',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['across_setting_id']);`,
                    // @formatter:on
                },
                {
                    No: 1618,
                    Id: '204',
                    TestName: 'Delete the token generator of the second admin user',
                    Url: '/sites/token-generators/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['across_generator_id']);`,
                    // @formatter:on
                },
                {
                    No: 1619,
                    Id: '205',
                    TestName: 'Delete the instance of the second admin user',
                    Url: '/sites/instances/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['across_instance_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['across_setting_before'];
                        delete this.temp['across_instance_id'];
                        delete this.temp['across_generator_id'];
                        delete this.temp['across_setting_id'];
                        delete this.temp['across_token'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1620,
                    Id: '206',
                    TestName: 'Delete the customer saved above',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_name: 'ACROSS_ALICE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedRowsCount).eql(1);`,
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
            tests: [
                {
                    TestName: 'Negative test cases for Get Token System APIs',
                },
                {
                    No: 1621,
                    Id: '1',
                    TestName: 'Get token without body',
                    Url: '/system-api/$admin_path/token',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.success).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 1622,
                    Id: '2',
                    TestName: 'Get token without u/p or refresh_token',
                    Url: '/system-api/$admin_path/token',
                    Body: {},
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Please provide token request with ['u', 'p'] or ['refresh_token'].");
                    `,
                    // @formatter:on
                },
                {
                    No: 1623,
                    Id: '3',
                    TestName: 'Get token with name but without u/p or refresh_token',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        name: 'customers_token',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Please provide token request with ['u', 'p'] or ['refresh_token'].");`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Call External System APIs',
                },
                {
                    No: 1624,
                    Id: '4',
                    TestName: 'call external api with wrong url',
                    Url: '/system-api/$admin_path/call-external-api',
                    Body: {
                        url: 'full_url_here',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Invalid URL');`,
                    // @formatter:on
                },
                {
                    No: 1625,
                    Id: '5',
                    TestName: 'call external api with empty string url',
                    Url: '/system-api/$admin_path/call-external-api',
                    Body: {
                        url: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide url as string.');`,
                    // @formatter:on
                },
                {
                    No: 1626,
                    Id: '5A',
                    TestName: 'call external api without body',
                    Url: '/system-api/$admin_path/call-external-api',
                    Body: {
                        url: 'https://www.google.com/',
                        method: 'POST',
                    },
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 15000, // calls a site of the internet : a name which is not resolved for a moment is asked again.
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.success).true;`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Get Secret Keys System APIs',
                },
                {
                    No: 1627,
                    Id: '6',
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
                            if (item.name === "S3 Service") this.temp['common-1'] = item;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1628,
                    Id: '7',
                    TestName: 'Get secret keys without body',
                    Url: '/system-api/$admin_path/get-secret-by-name',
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
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1629,
                    Id: '8',
                    TestName: 'Get secret keys with empty keys',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [],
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
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 1630,
                    Id: '9',
                    TestName: 'Get secret keys with empty string as keys',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: {
                        keys: [
                            '',
                            '',
                        ],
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
                    Validate: `expect(resp.data).eql([null,null]);`,
                    // @formatter:on
                },
                {
                    No: 1631,
                    Id: '10',
                    TestName: 'Get secret keys as array of objects',
                    Url: '/system-api/$admin_path/get-secret-by-name',
                    Body: [
                        {
                            keys: [
                                'common.secret',
                            ],
                        },
                        {
                            keys: [
                                'common.secret',
                            ],
                        },
                    ],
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
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Get Redis Keys System APIs',
                },
                {
                    No: 1632,
                    Id: '11',
                    TestName: 'Get Redis key without body',
                    Url: '/system-api/$admin_path/get-redis-key',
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
                    No: 1633,
                    Id: '12',
                    TestName: 'Provide keys as string',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: '',
                    },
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
                    No: 1634,
                    Id: '13',
                    TestName: 'Provide keys as [""]',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            '',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([null]);`,
                    // @formatter:on
                },
                {
                    No: 1635,
                    Id: '14',
                    TestName: 'Provide keys as ""',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: '',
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
                    TestName: 'Negative test cases for Set Redis Keys System APIs',
                },
                {
                    No: 1636,
                    Id: '15',
                    TestName: 'Set Redis key without key value',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: '',
                            value: 'bhavesh',
                            ttl: 10,
                        },
                    ],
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
                    No: 1637,
                    Id: '16',
                    TestName: 'Set Redis key without given value',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'name',
                            value: '',
                            ttl: 10,
                        },
                    ],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Property 'value' is required field.");`,
                    // @formatter:on
                },
                {
                    No: 1638,
                    Id: '17',
                    TestName: 'Set Redis key, provide ttl value as string',
                    Url: '/system-api/$admin_path/set-redis-key',
                    Body: [
                        {
                            key: 'name',
                            value: 'Bhavesh',
                            ttl: '10',
                        },
                    ],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("You can provide ttl value as positive number greater than or equal to 1.");`,
                    // @formatter:on
                },
                {
                    No: 1639,
                    Id: '18',
                    TestName: 'Set Redis key without body',
                    Url: '/system-api/$admin_path/set-redis-key',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide array of objects with ['key', 'value', 'ttl'] properties to set in redis.");`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Remove Redis Keys System APIs',
                },
                {
                    No: 1640,
                    Id: '19',
                    TestName: 'Remove above Redis key API, without body',
                    Url: '/system-api/$admin_path/remove-redis-key',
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
                    No: 1641,
                    Id: '20',
                    TestName: 'Remove above Redis key API, give keys as string',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: {
                        keys: '',
                    },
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
                    No: 1642,
                    Id: '21',
                    TestName: 'Remove above Redis key API, give keys as array of empty string',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: {
                        keys: [
                            '',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).true;`,
                    // @formatter:on
                },
                {
                    No: 1643,
                    Id: '22',
                    TestName: 'Remove above Redis key API, give body as empty string',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: '',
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
                    TestName: 'Negative test cases for Reset database cache System APIs',
                },
                {
                    No: 1644,
                    Id: '23',
                    TestName: 'System api Reset databse cache, With give instance as empty string',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
                    Body: {
                        instance: '',
                        database: 'inventory',
                        collection: 'users',
                    },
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
                    No: 1645,
                    Id: '24',
                    TestName: 'System api Reset databse cache, With give instance as empty string',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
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
                    TestName: 'Negative test cases for Reset custom apis cache System APIs',
                },
                {
                    No: 1646,
                    Id: '25',
                    TestName: 'Reset redis cache custom apis, give custom api name as empty string',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    Body: {
                        name: '',
                    },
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
                    No: 1647,
                    Id: '26',
                    TestName: 'Reset redis cache custom apis, give custom api name as empty array',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    Body: {
                        name: [],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide name value as string.");`,
                    // @formatter:on
                },
                {
                    No: 1648,
                    Id: '27',
                    TestName: 'Reset redis cache custom apis, give empty body',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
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
                    TestName: 'Negative test cases for Reset System apis cache System APIs',
                },
                {
                    No: 1649,
                    Id: '28',
                    TestName: 'Reset redis cache for system apis, give name as empty string',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    Body: {
                        name: '',
                    },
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
                    No: 1650,
                    Id: '29',
                    TestName: 'Reset redis cache for system apis, give name as empty array',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    Body: {
                        name: [],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide name value as string.");`,
                    // @formatter:on
                },
                {
                    No: 1651,
                    Id: '30',
                    TestName: 'Reset redis cache for system apis, give empty body',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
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
                    TestName: 'Negative test cases for Get table meta data System APIs',
                },
                {
                    No: 1652,
                    Id: '31',
                    TestName: 'Get table meta data, give instance as empty string',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: '',
                        database: 'inventory',
                        collection: 'customers',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide instance value in sys.system.getTableMeta.");`,
                    // @formatter:on
                },
                {
                    No: 1653,
                    Id: '32',
                    TestName: 'Get table meta data, give body empty',
                    Url: '/system-api/$admin_path/get-table-meta',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql("must have required property 'collection'");
                        expect(resp.errors[5].message).eql("Please provide database value in sys.system.getTableMeta.");
                    `,
                    // @formatter:on
                },
                {
                    No: 1654,
                    Id: '33',
                    TestName: 'Get table meta data, give body as empty array',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Activate Utitlity class version System APIs',
                },
                {
                    No: 1655,
                    Id: '38',
                    TestName: 'Save new Utility class to test wrong version Activation',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1097']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("VersionActivationCheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['u_class_8'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Activate Custom API version System APIs',
                },
                {
                    No: 1656,
                    Id: '44',
                    TestName: 'Save cutom api with versions',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1098']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-sandbox-timeout': 50000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/versionCustomApiNegativeMethod");
                        expect(resp.data.name).eql("versionCustomApiNegativeMethod");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Negative test cases for Activate Scheduler version System APIs',
                },
                {
                    No: 1657,
                    Id: '50',
                    TestName: 'Save scheduler with versions',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1099']();`,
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
                        resp.data.versions.forEach((res) => {
                          if (res.name === 'v1') expect(res.isActive).true;
                        });
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['scheduler_id_34'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: '52,53,54,55,56,57,58,59 For ticket 312',
                },
                {
                    No: 1658,
                    Id: '52',
                    TestName: 'Get Redis key with empty array',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: [],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide object with [keys] properties in sys.system.getRedisKey.");`,
                    // @formatter:on
                },
                {
                    No: 1659,
                    Id: '53',
                    TestName: 'Remove above Redis key API, with empty array in body',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: [],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide object with [keys] properties in sys.system.getRedisKey.");`,
                    // @formatter:on
                },
                {
                    No: 1660,
                    Id: '54',
                    TestName: 'System api Reset databse cache, With empty array in body',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 1661,
                    Id: '55',
                    TestName: 'Reset redis cache custom apis, give empty array in body',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 1662,
                    Id: '56',
                    TestName: 'Reset redis cache custom apis, give wrong custom api name',
                    Url: '/system-api/$admin_path/reset-redis-cache-custom-apis',
                    Body: {
                        name: 'asdf',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find custom API with name 'asdf'.");`,
                    // @formatter:on
                },
                {
                    No: 1663,
                    Id: '57',
                    TestName: 'Reset redis cache for system apis, give empty array as body',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 1664,
                    Id: '58',
                    TestName: 'Reset redis cache for system apis, give wrong system api name',
                    Url: '/system-api/$admin_path/reset-redis-cache-system-apis',
                    Body: {
                        name: 'asdf',
                    },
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
                    TestName: '56 & 60 For ticket 307',
                },
                {
                    No: 1665,
                    Id: '60',
                    TestName: 'System api Reset databse cache, With give wrong instance name',
                    Url: '/system-api/$admin_path/reset-redis-cache-db',
                    Body: {
                        instance: 'asdf',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Instance with name 'asdf' does not exist.");`,
                    // @formatter:on
                },
                {
                    TestName: '61 To 66 For ticket 346',
                },
                {
                    No: 1666,
                    Id: '61',
                    TestName: 'must be array',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'Event_name',
                        eventData: {
                            some: 'data',
                        },
                        executeListeners: {},
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("must be array");`,
                    // @formatter:on
                },
                {
                    No: 1667,
                    Id: '62',
                    TestName: 'must be string',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'Event_name',
                        eventData: {
                            some: 'data',
                        },
                        executeListeners: [
                            {},
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("must be string");`,
                    // @formatter:on
                },
                {
                    No: 1668,
                    Id: '63',
                    TestName: 'must NOT have additional properties',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'Event_name',
                        Test: 'Jigar',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("must NOT have additional properties");`,
                    // @formatter:on
                },
                {
                    No: 1669,
                    Id: '64',
                    TestName: 'Event not found with name: \'Event_name\', adminId: xyz\'',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'Event_name',
                        eventData: {
                            some: 'data',
                        },
                        executeListeners: [],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Event not found with name: 'Event_name', adminId");`,
                    // @formatter:on
                },
                {
                    No: 1670,
                    Id: '65',
                    TestName: 'Create event with name evtCheck',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'evtCheck',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('evtCheck');`,
                    // @formatter:on
                },
                {
                    No: 1671,
                    Id: '66',
                    TestName: 'Listener not found with name \'xyz\'.',
                    Url: '/system-api/$admin_path/emit-event',
                    Body: {
                        name: 'evtCheck',
                        eventData: {
                            some: 'data',
                        },
                        executeListeners: [
                            'eChkGetList',
                            'eChkSaveList',
                            'eChkDalList',
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Listener not found with name");`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
