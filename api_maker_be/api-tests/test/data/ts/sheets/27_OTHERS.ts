import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'OTHERS',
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
                    No: 1943,
                    Id: '1',
                    TestName: 'Create Collection Settings Of orders Table',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instanceName: '6243e4c8a3b1eac52c869ffc',
                        databaseName: 'inventory',
                        collectionName: 'orders',
                        apiId: '__COLLECTION_SETTINGS__',
                        instanceApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let instanceColSetting: T.IInstanceApiSettingsTypes = {
                                enableCaching: false,
                                amCanUseQueryApi: false,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                                // No value = pick up authProviders from default secret
                                // Empty Array = Only AM authorization required because we are overriding default secret's authProviders
                                // authProviders: [],

                            };
                            module.exports = instanceColSetting;
                        `,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.collectionName).eql("orders");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['CollectionId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1944,
                    Id: '2',
                    TestName: 'Set caching enable true in Colleciton settings',
                    Url: '/sites/instance-api-settings/$colId/replace?select=_id',
                    Method: 'PUT',
                    Body: {
                        instance: '6243e4c8a3b1eac52c869ffc',
                        databaseName: 'inventory',
                        collectionName: 'orders',
                        apiId: '__COLLECTION_SETTINGS__',
                        instanceApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let instanceColSetting: T.IInstanceApiSettingsTypes = {
                                enableCaching: true,
                                amCanUseQueryApi: false,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                authProviders: [],

                            };
                            module.exports = instanceColSetting;
                        `,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$colId', this.temp['CollectionId']);
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.acknowledged).eql(true);
                        expect(resp.data.modifiedCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1945,
                    Id: '4',
                    TestName: 'Get orders Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/orders',
                    Method: 'GET',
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
                    No: 1946,
                    Id: '5',
                    TestName: 'Get orders Data as Cache',
                    Url: '/schema/$admin_path/mysql_8/inventory/orders',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 1947,
                    Id: '6',
                    TestName: 'Set caching enable false in Colleciton settings',
                    Url: '/sites/instance-api-settings/$colId/replace?select=_id',
                    Method: 'PUT',
                    Body: {
                        instance: '6243e4c8a3b1eac52c869ffc',
                        databaseName: 'inventory',
                        collectionName: 'orders',
                        apiId: '__COLLECTION_SETTINGS__',
                        instanceApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let instanceColSetting: T.IInstanceApiSettingsTypes = {
                                enableCaching: false,
                                amCanUseQueryApi: false,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                authProviders: [],

                            };
                            module.exports = instanceColSetting;
                        `,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$colId', this.temp['CollectionId']);
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.acknowledged).eql(true);
                        expect(resp.data.modifiedCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1948,
                    Id: '7',
                    TestName: 'Get orders Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/orders',
                    Method: 'GET',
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
                    No: 1949,
                    Id: '8',
                    TestName: 'Get orders Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/orders',
                    Method: 'GET',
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
                    No: 1950,
                    Id: '9',
                    TestName: 'Get orders Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/orders',
                    Method: 'GET',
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
                    No: 1951,
                    Id: '10',
                    TestName: 'Delete Collection settings',
                    Url: '/sites/instance-api-settings/$colId',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$colId',this.temp['CollectionId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['CollectionId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['CollectionId'];`,
                    // @formatter:on
                },
                {
                    No: 1952,
                    Id: '11',
                    TestName: 'Create Collection Settings Of Countries Table',
                    Url: '/sites/instance-api-settings',
                    Body: {
                        instance: '6243e4c8a3b1eac52c869ffc',
                        databaseName: 'inventory',
                        collectionName: 'customers_strs',
                        apiId: '__COLLECTION_SETTINGS__',
                        instanceApiSettingCode: `
                            import * as T from 'types';

                            /**
                             * moment, _ are global objects available.
                             */
                            let instanceColSetting: T.IInstanceApiSettingsTypes = {
                                enableCaching: false,
                                amCanUseQueryApi: false,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                                // No value = pick up authProviders from default secret
                                // Empty Array = Only AM authorization required because we are overriding default secret's authProviders
                                // authProviders: [],

                            };
                            module.exports = instanceColSetting;
                        `,
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.collectionName).eql("customers_strs");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['CountriesId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1953,
                    Id: '13',
                    TestName: 'Get customers_strs Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/customers_strs',
                    Method: 'GET',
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
                    No: 1954,
                    Id: '14',
                    TestName: 'Get customers_strs Data as api',
                    Url: '/schema/$admin_path/mysql_8/inventory/customers_strs',
                    Method: 'GET',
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
                    No: 1955,
                    Id: '15',
                    TestName: 'Delete Collection settings',
                    Url: '/sites/instance-api-settings/$colId',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$colId',this.temp['CountriesId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['CountriesId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['CountriesId'];`,
                    // @formatter:on
                },
                {
                    No: 1956,
                    Id: '17',
                    TestName: 'Native Package Loading',
                    Url: '/sites/types/$admin_path/get-common-types-from-be',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        expect(resp.statusCode).eql(200);
                        // The sandboxes of API Maker v4 hold the packages of the account only (test_admin_user.json5 adds moment) :
                        // the editors get the declarations of those, next to the ones of Node.js.
                        expect(!!resp.data["file:///node_modules/@types/node/path.d.ts"]).eql(true);
                        expect(Object.keys(resp.data).some(key => key.startsWith('file:///node_modules/moment/') && key.endsWith('.d.ts'))).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '19,20,21,22 For Ticket 294',
                },
                {
                    No: 1958,
                    Id: '19',
                    TestName: 'Create Dev User',
                    Url: '/sites/users',
                    Body: {
                        name: 'DevCheck',
                        email: 'devcheck@temp.com',
                        password: 'deccheck',
                        user: '',
                        userType: 'DEVELOPER',
                        apiPath: 'devcheck',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql('DevCheck');
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['devUserId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1959,
                    Id: '20',
                    TestName: 'Get Created Dev User',
                    Url: '/sites/users/$devUserIdPath',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$devUserIdPath',this.temp['devUserId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql('DevCheck');
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                },
                {
                    No: 1960,
                    Id: '21',
                    TestName: 'Update Created Dev User',
                    Url: '/sites/users/$devUserIdPath?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1035']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$devUserIdPath',this.temp['devUserId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data._id).eql(this.temp['devUserId']);
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                },
                {
                    No: 1961,
                    Id: '22',
                    TestName: 'Delete Created Dev User',
                    Url: '/sites/users/$devUserIdPath',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$devUserIdPath',this.temp['devUserId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql('DevCheck');
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['devUserId'];`,
                    // @formatter:on
                },
                {
                    TestName: '23,24 For Ticket 145',
                },
                {
                    No: 6492,
                    Id: '22xx',
                    TestName: 'Nodes Dashboard [Full System Information]',
                    Url: '/sites/instances/root/get-full-system-information',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(parseInt(resp.data[0].memory.rss.split(' ')[0])).gt(1);
                        expect(resp.data[0].version).to.be.a('string');
                        expect(parseInt(resp.data[0].countCPUs)).gt(1);
                        expect(resp.statusCode).eql(200);
                        
                        expect(parseInt(resp.data[0].totalMemory.split(' ')[0])).gt(1);
                        expect(parseInt(resp.data[0].freeMemory.split(' ')[0])).gt(1);

                    `,
                    // @formatter:on
                },
                {
                    No: 6493,
                    Id: '22x',
                    TestName: 'Nodes Dashboard [Dashboard summary]',
                    Url: '/sites/instances/summary-dashboard',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.logInformation.dbName).to.be.a('string').and.not.empty;
                        expect(resp.data.logInformation.totalLogs).gte(0);
                        expect(resp.data.redisOverview.externalAvgLatency).gte(0);
                        expect(resp.data.redisOverview.externalTotalRedisKeys).gte(0);
                        expect(resp.data.redisOverview.internalAvgLatency).gte(0);
                        expect(resp.data.redisOverview.internalTotalRedisKeys).gte(0);
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '25,26,27,28,29 For Ticket 133',
                },
                {
                    TestName: '30-65 For Ticket 329',
                },
                {
                    No: 1962,
                    Id: '30',
                    TestName: 'Save Instance for MongoDb',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1170']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMongoDb');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_id_30'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1963,
                    Id: '31',
                    TestName: 'Update above instance',
                    Url: '/sites/instances/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1171']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['instance_id_30'];
                        finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_30']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1964,
                    Id: '32',
                    TestName: 'Test above Instance',
                    Url: '/sites/instances/test-instance',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1172']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1965,
                    Id: '33',
                    TestName: 'Get above instance and test updated information',
                    Url: '/sites/instances/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_30']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.maxPoolConnections).eql(10);
                        expect(resp.data.name).eql('instanceTestMongoDb');
                    `,
                    // @formatter:on
                },
                {
                    TestName: '34,40,46,52,58,64 For Ticket 484',
                },
                {
                    No: 1966,
                    Id: '34',
                    TestName: 'Make inactive above instance',
                    Url: '/sites/instances/$admin_path',
                    Method: 'put',
                    Body: {
                        active: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_30']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.active).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 6494,
                    Id: '34x',
                    TestName: 'Delete the instance made above',
                    Url: '/sites/instances/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_30']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMongoDb');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_id_30'];`,
                    // @formatter:on
                },
                {
                    No: 1967,
                    Id: '36',
                    TestName: 'Save Instance for Mysql',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1173']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMysql');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_id_36'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1968,
                    Id: '37',
                    TestName: 'Update above instance',
                    Url: '/sites/instances/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1174']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['instance_id_36'];
                        finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_36']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1969,
                    Id: '38',
                    TestName: 'Test above Instance',
                    Url: '/sites/instances/test-instance',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1175']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1970,
                    Id: '39',
                    TestName: 'Get above instance and test updated information',
                    Url: '/sites/instances/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_36']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.maxPoolConnections).eql(10);
                        expect(resp.data.name).eql('instanceTestMysql');
                    `,
                    // @formatter:on
                },
                {
                    No: 1971,
                    Id: '40',
                    TestName: 'Make inactive above instance',
                    Url: '/sites/instances/$admin_path',
                    Method: 'put',
                    Body: {
                        active: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_36']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.active).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 6495,
                    Id: '40x',
                    TestName: 'Delete the instance made above',
                    Url: '/sites/instances/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_36']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMysql');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_id_36'];`,
                    // @formatter:on
                },
                {
                    No: 1972,
                    Id: '42',
                    TestName: 'Save Instance for MariaDb',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1176']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMariaDb');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_id_42'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1973,
                    Id: '43',
                    TestName: 'Update above instance',
                    Url: '/sites/instances/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1177']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['instance_id_42'];
                        finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_42']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1974,
                    Id: '44',
                    TestName: 'Test above Instance',
                    Url: '/sites/instances/test-instance',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1178']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1975,
                    Id: '45',
                    TestName: 'Get above instance and test updated information',
                    Url: '/sites/instances/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_42']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.maxPoolConnections).eql(10);
                        expect(resp.data.name).eql('instanceTestMariaDb');
                    `,
                    // @formatter:on
                },
                {
                    No: 1976,
                    Id: '46',
                    TestName: 'Make inactive above instance',
                    Url: '/sites/instances/$admin_path',
                    Method: 'put',
                    Body: {
                        active: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_42']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.active).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 6496,
                    Id: '46x',
                    TestName: 'Delete the instance made above',
                    Url: '/sites/instances/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_42']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestMariaDb');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_id_42'];`,
                    // @formatter:on
                },
                {
                    No: 1977,
                    Id: '48',
                    TestName: 'Save Instance for PostgreSql',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1179']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestPostgreSql');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_id_48'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1978,
                    Id: '49',
                    TestName: 'Update above instance',
                    Url: '/sites/instances/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1180']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['instance_id_48'];
                        finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_48']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1979,
                    Id: '50',
                    TestName: 'Test above Instance',
                    Url: '/sites/instances/test-instance',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1181']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1980,
                    Id: '51',
                    TestName: 'Get above instance and test updated information',
                    Url: '/sites/instances/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_48']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.maxPoolConnections).eql(10);
                        expect(resp.data.name).eql('instanceTestPostgreSql');
                    `,
                    // @formatter:on
                },
                {
                    No: 1981,
                    Id: '52',
                    TestName: 'Make inactive above instance',
                    Url: '/sites/instances/$admin_path',
                    Method: 'put',
                    Body: {
                        active: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_48']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.active).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 6497,
                    Id: '52x',
                    TestName: 'Delete the instance made above',
                    Url: '/sites/instances/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path',this.temp['instance_id_48']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('instanceTestPostgreSql');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['instance_id_48'];`,
                    // @formatter:on
                },
                {
                    TestName: '66-70 For Ticket 354',
                },
                {
                    No: 1992,
                    Id: '66',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1057']();`,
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
                        expect(resp.data.path).eql("/uCheck");
                        expect(resp.data.name).eql("uCheck");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['utilCheck'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1993,
                    Id: '67',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/uCheck',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("uCheck");`,
                    // @formatter:on
                },
                {
                    No: 1994,
                    Id: '68',
                    TestName: 'Update above API',
                    Url: '/sites/functions/$adminValue/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1058']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$adminValue', this.temp['utilCheck']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1995,
                    Id: '69',
                    TestName: 'Create Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$apiId', this.temp['utilCheck']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("sCheck75");`,
                    // @formatter:on
                },
                {
                    No: 1996,
                    Id: '70',
                    TestName: 'Use above Updated api',
                    Url: '/custom-api/$admin_path/uCheck',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("utilCheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['getApiLog'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 1997,
                    Id: '72',
                    TestName: 'Create Custom API 4 Utility',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("sysSupportInUtility");
                        expect(resp.data.path).eql("/sysSupport-InUtility");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom4Util'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: '73-76 For Ticket 321',
                },
                {
                    No: 1998,
                    Id: '73',
                    TestName: 'Create Utility',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Sys_utility");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['utilityId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1999,
                    Id: '74',
                    TestName: 'Update Above Utility',
                    Url: '/sites/utility-classes/$adminPathId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$adminPathId', this.temp['utilityId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['utilityId']);`,
                    // @formatter:on
                },
                {
                    No: 2000,
                    Id: '75',
                    TestName: 'Create Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$apiId', this.temp['utilCheck']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("sCheck76");`,
                    // @formatter:on
                },
                {
                    TestName: '77 - 82 For Ticket 275',
                },
                {
                    No: 2001,
                    Id: '77',
                    TestName: 'Create Custom API having Schema',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("schemaCheckInCustomApi");
                        expect(resp.data.path).eql("/schemaCheck-InCustomApi");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom4Schema'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2002,
                    Id: '78',
                    TestName: 'Update Custom API having Schema',
                    Url: '/sites/functions/$adminValue/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$adminValue', this.temp['custom4Schema']);
                    `,
                    // @formatter:on
                },
                {
                    No: 2003,
                    Id: '79',
                    TestName: 'Use above Updated api',
                    Url: '/custom-api/$admin_path/schemaCheckInCustomApi',
                    Body: {
                        fName: 'Goswami',
                        lName: '',
                        mobile: '3',
                        email: 'Austen_Reilly64@example.com',
                        isMarried: 'Y',
                        isActive: false,
                        dob: '2022-05-20T03:12:42.052Z',
                        version: [
                            {
                                name: 'Haylie',
                            },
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
                    Validate: `
                        expect(resp.errors[0].message).eql("Property 'fName' should have maximum length of '5'.");
                        expect(resp.errors[1].message).eql("Please provide valid 'lName' field with type 'string'.");
                        expect(resp.errors[2].message).eql("Please provide minimum '1000000000' for 'mobile' field.");
                        expect(resp.errors[3].message).eql("Please provide valid 'version.isActive' field with type 'boolean'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2004,
                    Id: '80',
                    TestName: 'Use above Updated api',
                    Url: '/custom-api/$admin_path/schemaCheckInCustomApi',
                    Body: {
                        fName: 'Patel',
                        lName: 'jigar',
                        mobile: '9879879879',
                        email: 'Austen_Reilly64@example.com',
                        isMarried: 'Y',
                        isActive: false,
                        dob: '2022-05-20T03:12:42.052Z',
                        version: [
                            {
                                name: 'Haylie',
                                isActive: 'y',
                            },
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
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid 'qParam1' field with type 'string'.");`,
                    // @formatter:on
                },
                {
                    No: 2005,
                    Id: '81',
                    TestName: 'Use above Updated api',
                    Url: '/custom-api/$admin_path/schemaCheckInCustomApi',
                    Body: {
                        fName: 'Patel',
                        lName: 'jigar',
                        mobile: '9879879879',
                        email: 'Austen_Reilly64@example.com',
                        isMarried: 'Y',
                        isActive: false,
                        dob: '2022-05-20T03:12:42.052Z',
                        version: [
                            {
                                name: 'Haylie',
                                isActive: 'y',
                            },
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
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid 'qParam1' field with type 'string'.");`,
                    // @formatter:on
                },
                {
                    No: 2006,
                    Id: '82',
                    TestName: 'Use above Updated api',
                    Url: '/custom-api/$admin_path/schemaCheckInCustomApi',
                    QueryParams: {
                        qParam1: 159,
                    },
                    Body: {
                        fName: 'Patel',
                        lName: 'jigar',
                        mobile: '9879879879',
                        email: 'Austen_Reilly64@example.com',
                        isMarried: 'N',
                        isActive: false,
                        dob: '2022-05-20T03:12:42.052Z',
                        version: [
                            {
                                name: 'Haylie',
                                isActive: 'y',
                            },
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
                        expect(resp.data.body.fName).eql("Patel");
                        expect(resp.data.body.lName).eql("jigar");
                        expect(resp.data.queryParam.qParam1).eql("159");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '83 to 92 for ticket 434',
                    Url: '/sites/users/',
                    Method: 'delete',
                },
                {
                    No: 2007,
                    Id: '83',
                    TestName: 'Create another user with userType:ADMIN',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4028']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiPath).eql("admin83");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin_83'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 2008,
                    Id: '84',
                    TestName: 'Get all secrets and check default secret created for above user',
                    Url: '/sites/secrets/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2009,
                    Id: '85',
                    TestName: 'Get all groups and check default group created for above user',
                    Url: '/sites/groups/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2010,
                    Id: '86',
                    TestName: 'Get all api users and check default api user created for above user',
                    Url: '/sites/api-users/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2011,
                    Id: '87',
                    TestName: 'Delete the admin user above added',
                    Url: '/sites/users/$admin_83',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_83', this.temp['admin_83']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['admin_83']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['admin_83'];`,
                    // @formatter:on
                },
                {
                    No: 2012,
                    Id: '88',
                    TestName: 'Create another user with userType:DEVELOPER',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4028']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.userType = "DEVELOPER";
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiPath).eql("admin83");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin_83'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 2013,
                    Id: '89',
                    TestName: 'Get all secrets and check default secret created for above user',
                    Url: '/sites/secrets/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2014,
                    Id: '90',
                    TestName: 'Get all groups and check default group created for above user',
                    Url: '/sites/groups/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2015,
                    Id: '91',
                    TestName: 'Get all api users and check default api user created for above user',
                    Url: '/sites/api-users/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = this.temp['admin_83']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).eql("Default");`,
                    // @formatter:on
                },
                {
                    No: 2016,
                    Id: '92',
                    TestName: 'Delete the admin user above added',
                    Url: '/sites/users/$admin_83',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_83', this.temp['admin_83']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['admin_83']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['admin_83'];`,
                    // @formatter:on
                },
                // Store-dependent NPM search test (Id 96) removed to keep test-single self-contained.
                {
                    TestName: '97 to 106 for ticket 417',
                },
                {
                    No: 2017,
                    Id: '97',
                    TestName: 'Hit API Get databases and it will create dbConnection which will show on Dashboard',
                    Url: '/sites/instances/$admin_path/get-databases',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceIds = [ST.g.instances.mongodb._id.toString()];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 2018,
                    Id: '97A',
                    TestName: 'Get full system information of Dashboard',
                    Url: '/sites/instances/$admin_path/get-full-system-information',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let item = _.find(resp.data,o=>o.dbConnections.length>=1);
                        expect((_.find(item.dbConnections,o=>o.instanceName==="mongodb")).type).eql("MONGO_DB");
                    `,
                    // @formatter:on
                },
                {
                    No: 2019,
                    Id: '98',
                    TestName: 'get secrets',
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
                    PreHook: `
                        body.find.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if(item.name === "S3 Service") this.temp['s3_service'] = item;
                            if(item.name === "Default") this.temp['default'] = item;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 2020,
                    Id: '99',
                    TestName: 'Update \'S3 Service\' secret which is ACTIVE secret',
                    Url: '/sites/secrets/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['s3_service'];
                        finalUrl = finalUrl.replace('$id', this.temp['s3_service']._id);
                    `,
                    // @formatter:on
                },
                {
                    No: 2021,
                    Id: '100',
                    TestName: 'Get full system information of Dashboard',
                    Url: '/sites/instances/root/get-full-system-information',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].dbConnections.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 2022,
                    Id: '101',
                    TestName: 'Hit API Get databases and it will create dbConnection which will show on Dashboard',
                    Url: '/sites/instances/$admin_path/get-databases',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceIds = [ST.g.instances.mongodb._id.toString()];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 2023,
                    Id: '102',
                    TestName: 'Get full system information of Dashboard, now we will get mongodb connection',
                    Url: '/sites/instances/$admin_path/get-full-system-information',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let item = _.find(resp.data,o=>o.dbConnections.length>=1);
                        expect((_.find(item.dbConnections,o=>o.instanceName==="mongodb")).type).eql("MONGO_DB");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['s3_service'];`,
                    // @formatter:on
                },
                {
                    No: 2024,
                    Id: '105',
                    TestName: 'Hit API Get databases and it will create dbConnection which will show on Dashboard',
                    Url: '/sites/instances/$admin_path/get-databases',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceIds = [ST.g.instances.mongodb._id.toString()];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 2025,
                    Id: '106',
                    TestName: 'Get full system information of Dashboard, now we will get mongodb connection',
                    Url: '/sites/instances/$admin_path/get-full-system-information',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].dbConnections[0].type).eql("MONGO_DB");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['default'];`,
                    // @formatter:on
                },
                {
                    TestName: '107 to 116 for ticket 449',
                },
                {
                    No: 2026,
                    Id: '107',
                    TestName: 'Get all Admin users',
                    Url: '/sites/users/query',
                    Body: {
                        find: {
                            active: true,
                            userType: 'ADMIN',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['tempUser'] = _.find(resp.data, o=>o.name==='tempUser' && o.email === "tempUser@admin.com" && o.apiPath==='tempUser');`,
                    // @formatter:on
                },
                {
                    No: 2027,
                    Id: '107A',
                    TestName: 'Delete \'tempUser\' if find in above test case',
                    Url: '/sites/users/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `if (this.temp['tempUser']?._id) finalUrl=finalUrl+this.temp['tempUser']._id;`,
                    // @formatter:on
                },
                {
                    No: 2028,
                    Id: '107AA',
                    TestName: 'Add \'tempUser\' admin user with authorization, there is no register API',
                    Url: '/sites/users/',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5000']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("tempUser");`,
                    // @formatter:on
                },
                {
                    No: 2029,
                    Id: '107B',
                    TestName: 'Remove ST.accessToken so it will not set default authorization',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['accessToken'] = ST.accessToken;
                        ST.accessToken = "";
                        this.temp['token'] = ST.g.token;
                        ST.g.token = "";
                    `,
                    // @formatter:on
                },
                {
                    No: 2030,
                    Id: '108',
                    TestName: 'Nobody can register : the register API is removed, so it is not found',
                    Url: '/sites/users/register',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5000']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                },
                {
                    No: 2031,
                    Id: '108A',
                    TestName: 'Login in above user without authorization',
                    Url: '/sites/users/login',
                    Body: {
                        email: 'tempUser@admin.com',
                        password: 'U2FsdGVkX1/mxl1CZlsZaq/esAzmzEaxKVVT9HprQno=',
                        captcha: 'abcd_6666666666',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("tempUser");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['user108'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 2032,
                    Id: '108B',
                    TestName: 'Refresh-token API call without authorization',
                    Url: '/sites/users/refresh-token',
                    Body: {
                        refreshToken: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.refreshToken = this.temp['user108'].refreshToken;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.refreshToken).eql(this.temp['user108'].refreshToken);`,
                    // @formatter:on
                },
                {
                    No: 2033,
                    Id: '110',
                    TestName: 'Get all without authorization and x-am-authorization',
                    Method: 'get',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                },
                {
                    No: 2034,
                    Id: '111',
                    TestName: 'Get all custom APIs without authorization and x-am-authorization',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'authorization' header.");`,
                    // @formatter:on
                },
                // Store-dependent NPM search/version tests (Id 113, 114) removed; token restore moved to test 115.
                {
                    No: 2035,
                    Id: '115',
                    TestName: 'Delete the admin user above added',
                    Url: '/sites/users/$admin_path',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        ST.accessToken = this.temp['accessToken']; // restore token cleared in 107B (previously restored by removed store test 114)
                        ST.g.token = this.temp['token'];
                        finalUrl = finalUrl.replace('$admin_path', this.temp['user108']._id);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['user108']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['user108'];
                        delete this.temp['accessToken'];
                        delete this.temp['token'];
                    `,
                    // @formatter:on
                },
                // {
                //     TestName: '117 to 120 for ticket 551',
                // },
                {
                    No: 2036,
                    Id: '117',
                    TestName: 'Add \'allowedOrigins\' to the user settings, we allowed only \'4627\' port request',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id);`,
                    // @formatter:on
                },
                {
                    No: 2037,
                    Id: '118',
                    TestName: 'Hit Get all API with \'Origin: 4626\' and we will get an error of Cross origin',
                    Method: 'get',
                    Headers: {
                        Origin: 'http://localhost:4626',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Cross-Origin Request Blocked: The Same Origin Policy disallows reading the remote resource at http://localhost:4626");`,
                    // @formatter:on
                },
                {
                    No: 2038,
                    Id: '119',
                    TestName: 'Hit Get all API with \'Origin: 4627\' and we will get response',
                    Method: 'get',
                    Headers: {
                        Origin: 'http://localhost:4627',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 2039,
                    Id: '120',
                    TestName: 'Remove \'allowedOrigins\' to the user settings',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id);
                        body.settings.allowedOrigins = [];
                    `,
                    // @formatter:on
                },
                {
                    TestName: '121 to 156 for ticket 516',
                },
                {
                    TestName: 'Set \'acceptOnlyEncryptedData:true\' at API setting',
                },
                {
                    No: 2040,
                    Id: '121',
                    TestName: 'Save setting for save-single-multiple with \'acceptOnlyEncryptedData:true\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = ST.g.instances.mongodb.name;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-api'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2041,
                    Id: '122',
                    TestName: 'Save new customer without encrypted body and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 52238788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2042,
                    Id: '123',
                    TestName: 'Save new customer with encrypted body but not provide \'x-am-encrypted-payload\' and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2043,
                    Id: '124',
                    TestName: 'Save new customer with encrypted body and provide \'x-am-encrypted-payload\' and we will get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7007']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customer'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2044,
                    Id: '125',
                    TestName: 'Delete setting for save-single-multiple',
                    Url: '/sites/instance-api-settings',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['setting-api'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['setting-api']);`,
                    // @formatter:on
                },
                {
                    No: 2045,
                    Id: '126',
                    TestName: 'Delete above added user',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['customer'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['customer']);`,
                    // @formatter:on
                },
                {
                    TestName: 'Set \'acceptOnlyEncryptedData:true\' at Collection setting',
                },
                {
                    No: 2046,
                    Id: '127',
                    TestName: 'Save setting for collection customers with \'acceptOnlyEncryptedData:true\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-col'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2047,
                    Id: '128',
                    TestName: 'Save new customer without encrypted body and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 52238788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2048,
                    Id: '129',
                    TestName: 'Save new customer with encrypted body but not provide \'x-am-encrypted-payload\' and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2049,
                    Id: '130',
                    TestName: 'Save new customer with encrypted body and provide \'x-am-encrypted-payload\' and we will get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7007']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customer'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2050,
                    Id: '131',
                    TestName: 'Get customer with select:first_name and provide \'x-am-encrypted-payload\' and encrypt query param and we will get error',
                    Method: 'get',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "?select=first_name";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide encrypted payload, as this API supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2051,
                    Id: '132',
                    TestName: 'Get customer with select:first_name and provide \'x-am-encrypted-payload\' and encrypt query param and we will get success',
                    Method: 'get',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "?dataEncFE=" + this.ges(\`{data:{select:'first_name'},createdAt: '\${new Date().toISOString()}'}\`);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item).to.have.keys('_id','first_name');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 2052,
                    Id: '134',
                    TestName: 'Delete above Collection setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['setting-col'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['setting-col']);`,
                    // @formatter:on
                },
                {
                    No: 2053,
                    Id: '135',
                    TestName: 'Delete above added user',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['customer'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['customer']);`,
                    // @formatter:on
                },
                {
                    TestName: 'Set \'acceptOnlyEncryptedData:true\' at Database setting',
                },
                {
                    No: 2054,
                    Id: '136',
                    TestName: 'Save setting for database inventory with \'acceptOnlyEncryptedData:true\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-db'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2055,
                    Id: '137',
                    TestName: 'Save new customer without encrypted body and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 52238788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2056,
                    Id: '138',
                    TestName: 'Save new customer with encrypted body but not provide \'x-am-encrypted-payload\' and we will get error',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide 'x-am-encrypted-payload' header value as 'true' and encrypted values of body and query params, as this API 'SCHEMA_POST_BULK_INSERT' supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2057,
                    Id: '139',
                    TestName: 'Save new customer with encrypted body and provide \'x-am-encrypted-payload\' and we will get success',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7007']();`,
                    // @formatter:on
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.data.phone = 52238788;
                        body = { dataEncFE: this.getEncryptedData(body) }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customer'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2058,
                    Id: '140',
                    TestName: 'Get customer with select:first_name and provide \'x-am-encrypted-payload\' and encrypt query param and we will get error',
                    Method: 'get',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "?select=first_name";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide encrypted payload, as this API supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2059,
                    Id: '141',
                    TestName: 'Get customer with select:first_name and provide \'x-am-encrypted-payload\' and encrypt query param and we will get success',
                    Method: 'get',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "?dataEncFE=" + this.ges(\`{data:{select:'first_name'},createdAt: '\${new Date().toISOString()}'}\`);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item).to.have.keys('_id','first_name');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 2060,
                    Id: '143',
                    TestName: 'Delete above DB setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['setting-db'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['setting-db']);`,
                    // @formatter:on
                },
                {
                    No: 2061,
                    Id: '144',
                    TestName: 'Delete above added user',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['customer'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['customer']);`,
                    // @formatter:on
                },
                {
                    TestName: 'Set \'acceptOnlyEncryptedData:true\' at Custom API',
                },
                {
                    No: 2062,
                    Id: '145',
                    TestName: 'Save new custom API with acceptOnlyEncryptedData: true',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6026']();`,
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
                        expect(resp.data.path).eql("/acceptOnlyEncryptedDataTest");
                        expect(resp.data.name).eql("acceptOnlyEncryptedDataTest");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['acceptOnlyEncryptedDataTest'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2063,
                    Id: '146',
                    TestName: 'Use above api with plain text BODY and get error',
                    Url: '/custom-api/$admin_path/acceptOnlyEncryptedDataTest',
                    Body: 'BHAVESH',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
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
                        expect(resp.errors[0].message).eql("Please provide encrypted payload, as this API supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2064,
                    Id: '147',
                    TestName: 'Use above api with encrypted text BODY and get success',
                    Url: '/custom-api/$admin_path/acceptOnlyEncryptedDataTest',
                    Body: 'BHAVESH',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = { dataEncFE: this.getEncryptedData({data:body, createdAt: new Date()}) };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.body).eql("BHAVESH");`,
                    // @formatter:on
                },
                {
                    No: 2065,
                    Id: '148',
                    TestName: 'Use above api with encrypted BODY and exrypted QueryParams and we get success',
                    Url: '/custom-api/$admin_path/acceptOnlyEncryptedDataTest',
                    Body: 'BHAVESH',
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = { dataEncFE: this.getEncryptedData({data:body, createdAt: new Date()}) };
                        finalUrl = finalUrl + "?dataEncFE=" + this.ges(\`{data:{select:'first_name'},createdAt: '\${new Date().toISOString()}'}\`);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.body).eql("BHAVESH");
                        expect(resp.data.queryParam.select).eql("first_name");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Set \'acceptOnlyEncryptedData:true\' at System API setting',
                },
                {
                    No: 2066,
                    Id: '149',
                    TestName: 'Save system API with setting for Encrypt API \'acceptOnlyEncryptedData: true\'',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-149'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2067,
                    Id: '150',
                    TestName: 'Call Encrypt_data system API with plain text BODY',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'BHAVESH',
                    },
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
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
                        expect(resp.errors[0].message).eql("Please provide encrypted payload, as this API supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2068,
                    Id: '151',
                    TestName: 'Call Encrypt_data system API with Encrypted text BODY',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'BHAVESH',
                    },
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = { dataEncFE: this.getEncryptedData({data:body, createdAt: new Date()}) };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 2069,
                    Id: '152',
                    TestName: 'Delete above system API setting',
                    Url: '/sites/system-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-149'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-149']);`,
                    // @formatter:on
                },
                {
                    No: 2070,
                    Id: '153',
                    TestName: 'Save system API with setting for Get token API \'acceptOnlyEncryptedData: true\'',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.apiId = "GET_TOKEN";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-149'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2071,
                    Id: '154',
                    TestName: 'Call GET_TOKEN system API with plain text BODY',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'testApiUser',
                        p: 'testApiUser',
                    },
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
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
                        expect(resp.errors[0].message).eql("Please provide encrypted payload, as this API supports only encrypted payload.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2072,
                    Id: '155',
                    TestName: 'Call GET_TOKEN system API with Encrypted text BODY',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'testApiUser',
                        p: '12345',
                    },
                    Headers: {
                        authorization: '',
                        'x-am-encrypted-payload': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = { dataEncFE: this.getEncryptedData({data:body, createdAt: new Date()}) };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 2073,
                    Id: '156',
                    TestName: 'Delete above system API setting',
                    Url: '/sites/system-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-149'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-149']);`,
                    // @formatter:on
                },
                {
                    TestName: '157 to 170 for ticket 594',
                },
                {
                    No: 2074,
                    Id: '157',
                    TestName: 'Set order collection setting with enableCaching:true',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('__COLLECTION_SETTINGS__');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['setting-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2075,
                    Id: '158',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 2076,
                    Id: '159',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 2077,
                    Id: '160',
                    TestName: 'Get all products and select one \'id\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['pr'] = resp.data[0].id;
                        this.temp['price'] = resp.data[0].price;
                    `,
                    // @formatter:on
                },
                {
                    No: 2078,
                    Id: '161',
                    TestName: 'Update Products table data and it will reset the cache of the ORDERs table',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/',
                    Body: {
                        price: 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl+this.temp['pr'];
                        body.price = this.temp['price'];
                        finalUrl = finalUrl.replace('mongodb', 'mysql_8');
                    `,
                    // @formatter:on
                },
                {
                    No: 2079,
                    Id: '163',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 2080,
                    Id: '164',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 2081,
                    Id: '165',
                    TestName: 'Add new Products table data and it will not reset the cache of the ORDERs table',
                    Collection: 'products',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6067']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['new'] = resp.data.id;`,
                    // @formatter:on
                },
                {
                    No: 2082,
                    Id: '166',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 2083,
                    Id: '167',
                    TestName: 'Delete above added Products table data and it will reset the cache of the ORDERs table',
                    Collection: 'products',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + '/' +this.temp['new'];
                        finalUrl = finalUrl.replace('mongodb', 'mysql_8');
                    `,
                    // @formatter:on
                },
                {
                    No: 2084,
                    Id: '169',
                    TestName: 'Get all orders and check apiResponse',
                    Collection: 'orders',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(respHeaders['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 2085,
                    Id: '170',
                    TestName: 'Delete order collection setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['setting-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['setting-id']);`,
                    // @formatter:on
                },
                {
                    TestName: '180 to 183 for ticket 185',
                },
                {
                    No: 2095,
                    Id: '180',
                    TestName: 'Add new data into the \'all_types\' table of mysql_8',
                    Collection: 'all_types',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7000']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                },
                {
                    No: 2096,
                    Id: '181',
                    TestName: 'Get all data of \'all_types\'',
                    Collection: 'all_types',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 2097,
                    Id: '182',
                    TestName: 'Add new data into the \'all_types\' table of mariadb',
                    Collection: 'all_types',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7000']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mariadb');`,
                    // @formatter:on
                },
                {
                    No: 2098,
                    Id: '183',
                    TestName: 'Get all data of \'all_types\'',
                    Collection: 'all_types',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mariadb');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2);`,
                    // @formatter:on
                },
                {
                    TestName: '184 to 189 for ticket 659',
                },
                {
                    No: 2099,
                    Id: '184A',
                    TestName: 'Delete \'abcd\' database so below we can add',
                    Url: '/sites/instances/test/remove-database',
                    Body: {
                        instanceName: 'mongodb',
                        databaseName: 'abcd',
                    },
                },
                {
                    No: 2100,
                    Id: '184',
                    TestName: 'Add new database in mongodb',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'abcd',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 2101,
                    Id: '185',
                    TestName: 'Add new Collection in above added DB',
                    Url: '/sites/instances/$apiPath/$instanceName/abcd/collections',
                    Body: {
                        name: 'abcd',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 2102,
                    Id: '186',
                    TestName: 'Save schema for above collection with error code in conversionFun const fs = require(\'fs\'); Use above code and it will get an error.',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7003']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid value from [string, number, boolean, date, objectId, json, file, files].");`,
                    // @formatter:on
                },
                {
                    No: 2103,
                    Id: '187',
                    TestName: 'Save schema for above collection with error code in validatorFun console.log(require(__filename)); Use above code and it eill get an error.',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7004']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid value from [string, number, boolean, date, objectId, json, file, files].");`,
                    // @formatter:on
                },
                {
                    No: 2104,
                    Id: '188',
                    TestName: 'Save schema for above collection with error code in conversionFun console.log(require(__filename)); Use above code and it will get an error.',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7005']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid value from [string, number, boolean, date, objectId, json, file, files].");`,
                    // @formatter:on
                },
                {
                    No: 2105,
                    Id: '189',
                    TestName: 'Save schema for above collection with error code in validatorFun const fs = require(\'fs\'); Use above code and it eill get an error.',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7006']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid value from [string, number, boolean, date, objectId, json, file, files].");`,
                    // @formatter:on
                },
                {
                    TestName: '190 to 192 for ticket 660',
                },
                {
                    No: 2106,
                    Id: '190',
                    TestName: 'Create Utility class with the fucntion which is return an error.',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("UIShowProperErrorLine");`,
                    // @formatter:on
                },
                {
                    No: 2107,
                    Id: '191',
                    TestName: 'Create custom API and import above utitlity class',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7009']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("UIShowProperErrorLineCustomAPI");`,
                    // @formatter:on
                },
                {
                    No: 2108,
                    Id: '192',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/UIShowProperErrorLineCustomAPI',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].stack[0]).match(/^TypeError: (Cannot read properties of null \\(reading 'split'\\)|null is not an object \\(evaluating '.*split'\\))$/); /* V8 (Node sandbox) or JavaScriptCore (Bun sandbox) wording. */
                        expect(resp.errors[0].stack[1]).match(/^    at (UIShowProperErrorLine\\.)?add \\(utils\\/UIShowProperErrorLine.ts:4:\\d+\\)$/); /* V8 prints Class.method and its own column, JavaScriptCore (Bun sandbox) prints the method name only. */
                        expect(resp.errors[0].stack[2]).match(/^    at main \\(MainSandbox.ts:5:\\d+\\)$/); /* V8 (Node sandbox) and JavaScriptCore (Bun sandbox) report different columns for the same call. */
                    `,
                    // @formatter:on
                },
                {
                    TestName: '193 to 196 for ticket 650',
                },
                {
                    No: 2109,
                    Id: '193A',
                    TestName: 'Delete \'date_comparison\' database so below we can add',
                    Url: '/sites/instances/test/remove-database',
                    Body: {
                        instanceName: 'mongodb',
                        databaseName: 'date_comparison',
                    },
                },
                {
                    No: 2110,
                    Id: '193',
                    TestName: 'Add new database in mongodb',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'date_comparison',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 2111,
                    Id: '194',
                    TestName: 'Add new Collection in above added DB',
                    Url: '/sites/instances/$apiPath/$instanceName/date_comparison/collections',
                    Body: {
                        name: 'date_comparison',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 2112,
                    Id: '195',
                    TestName: 'Save schema for above collection',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7011']();`,
                    // @formatter:on
                },
                {
                    No: 2113,
                    Id: '196',
                    TestName: 'Find query on \'last_login\' field in above collection with string. In schema it type has date.',
                    Params: '/query',
                    Body: {
                        find: {
                            last_login: 'Bhavesh',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('inventory', 'date_comparison');
                        finalUrl = finalUrl.replace('customers', 'date_comparison');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('invalidValue');
                        expect(resp.errors[0].field).eql('last_login');
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Invalid date in 'last_login' field.");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '197 to 207 for ticket 669',
                },
                {
                    No: 2114,
                    Id: '197',
                    TestName: 'Save data in the date_comparison it will generate Auto increments',
                    Params: '/save-single-or-multiple',
                    Body: {
                        last_login: '2023-08-02T03:44:45.799Z',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('inventory', 'date_comparison');
                        finalUrl = finalUrl.replace('customers', 'date_comparison');
                    `,
                    // @formatter:on
                },
                {
                    No: 2115,
                    Id: '197A',
                    TestName: 'Get all the auto increment list',
                    Url: '/sites/instances/$admin_path/get-all-auto-increment',
                    Body: {},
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
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['auto-inc'] = _.find(resp.data,o=>o.instance==='mongodb' && o.database==='date_comparison');`,
                    // @formatter:on
                },
                {
                    No: 2116,
                    Id: '198',
                    TestName: 'Edit auto-increment',
                    Url: '/sites/instances/$admin_path/update-auto-increment-key',
                    Method: 'PUT',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['auto-inc'];
                        body.value = 5555;
                        body.id = 0;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log(resp.data);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['auto-inc-198'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 2117,
                    Id: '199',
                    TestName: 'Delete auto-increment',
                    Url: '/sites/instances/$admin_path/delete-auto-increment-key',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['auto-inc-198'];
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(this.temp['auto-inc-198']);`,
                    // @formatter:on
                },
                {
                    No: 2118,
                    Id: '200',
                    TestName: 'This test case has been dependent on above 193,194,195 test cases Here, we are save some data in added collection in test case 194',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('inventory', 'date_comparison');
                        finalUrl = finalUrl.replace('customers', 'date_comparison');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).eql(101);
                        expect(resp.data[1].customer_id).eql(102);
                    `,
                    // @formatter:on
                },
                {
                    No: 2119,
                    Id: '201',
                    TestName: 'Get all the auto increment list and check the above collection auto-increment are get in list, We have 101 number as value because the last saved number set in the value of auto-increment',
                    Url: '/sites/instances/$admin_path/get-all-auto-increment',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb")).value).eql('102');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['a-201'] = _.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb");`,
                    // @formatter:on
                },
                {
                    No: 2120,
                    Id: '202',
                    TestName: 'Now if we change the \'value = 500\' which is greater than the schema \'isAutoIncrementByAM.start = 100\' value. Now, the next save will have the increment value as 500.',
                    Url: '/sites/instances/$admin_path/update-auto-increment-key',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['a-201'];
                        body.value = 500;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.value).eql(500);`,
                    // @formatter:on
                },
                {
                    No: 2121,
                    Id: '203',
                    TestName: 'Here, we are save some data in added collection "date_comparison" and the auto-increment will start from the 501',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('inventory', 'date_comparison');
                        finalUrl = finalUrl.replace('customers', 'date_comparison');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).eql(501);
                        expect(resp.data[1].customer_id).eql(502);
                    `,
                    // @formatter:on
                },
                {
                    No: 2122,
                    Id: '204',
                    TestName: 'Get all the auto increment list and check the collection \'date-comparison\' auto-increment value has now changed to 502',
                    Url: '/sites/instances/$admin_path/get-all-auto-increment',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb")).value).eql('502');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['a-201'] = _.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb");`,
                    // @formatter:on
                },
                {
                    No: 2123,
                    Id: '205',
                    TestName: 'Now if we change the \'value = 10\' which is less than the schema \'isAutoIncrementByAM.start = 100\' value. Now, the next save will have the increment value as 100. and after save new data the \'value\' will be changed to in series of \'100\' as last data saved has.',
                    Url: '/sites/instances/$admin_path/update-auto-increment-key',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['a-201'];
                        body.value = 10;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.value).eql(10);
                        expect(resp.data.database).eql('date_comparison');
                    `,
                    // @formatter:on
                },
                {
                    No: 2124,
                    Id: '206',
                    TestName: 'Here, we are save some data in added collection "date_comparison" and it will check the last biggest number in database and auto-increment start from there',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('inventory', 'date_comparison');
                        finalUrl = finalUrl.replace('customers', 'date_comparison');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).eql(503);
                        expect(resp.data[1].customer_id).eql(504);
                    `,
                    // @formatter:on
                },
                {
                    No: 2125,
                    Id: '207',
                    TestName: 'Get all the auto increment list and check the collection \'date-comparison\' auto-increment value has now changed to 504, as per the database biggest number',
                    Url: '/sites/instances/$admin_path/get-all-auto-increment',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb")).value).eql('504');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['a-201'] = _.find(resp.data, o=> o.collection === "date_comparison" && o.instance === "mongodb");`,
                    // @formatter:on
                },
                {
                    TestName: '208 to 209 for ticket 688',
                },
                {
                    No: 2126,
                    Id: '208',
                    TestName: 'Add new developer user in \'Test\' Admin user',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('KRISHNA');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['kris'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 2127,
                    Id: '209',
                    TestName: 'Try to update above dev user and remove its api_path',
                    Url: '/sites/users/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7033']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id;
                        finalUrl = finalUrl.replace('$id', this.temp['kris']._id);
                        body.apiPath = "";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide apiPath.');`,
                    // @formatter:on
                },
                {
                    TestName: '210 to 213 for ticket 550',
                },
                {
                    No: 2128,
                    Id: '210',
                    TestName: 'Create multi level redis key in Redis dashboard',
                    Url: '/sites/instances/save-redis-keys',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 2129,
                    Id: '211',
                    TestName: 'Get all redis keys and check above deleted are present or not',
                    Url: '/sites/instances/get-redis-keys-tree',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=> o.text === 'SAVA'
                        && o.items[0].text === 'API_MAKER'
                        && o.items[0].items[0].text === 'Custom_api'
                        && o.items[0].items[0].items[0].text === 'sleepTime'
                        ))._id).eql('SAVA');
                    `,
                    // @formatter:on
                },
                {
                    No: 2130,
                    Id: '212',
                    TestName: 'Delete above added redis key parent and the all child keys deleted too',
                    Url: '/sites/instances/redis-keys-delete',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7035']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 2131,
                    Id: '213',
                    TestName: 'Get all redis keys and check above deleted are present or not',
                    Url: '/sites/instances/get-redis-keys-tree',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.text === 'SAVA').to.be.false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    TestName: '215 for ticket 709',
                },
                {
                    No: 2133,
                    Id: '215',
                    TestName: 'A find join to a table of another instance is refused : joins read the tables of the instance of the request only',
                    Collection: 'customers_strs',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7055']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('The table of another instance can not be read here');`,
                    // @formatter:on
                },
                {
                    TestName: '218 to 223 for ticket 722',
                },
                {
                    No: 2136,
                    Id: '218',
                    TestName: 'Create new group which does not have any permission',
                    Url: '/sites/groups',
                    Body: {
                        name: 'notPermission2',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['notPermissionGroup'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2137,
                    Id: '219',
                    TestName: 'Add setting of the \'get-table-meta\' system API with authTokenAMDB details',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['getTableMetaSetting'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2138,
                    Id: '220',
                    TestName: 'Get token for the \'CHIS\' managers which has the \'notPermission2\' groups',
                    Url: '/system-api/test/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7060']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['chisToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 2139,
                    Id: '221',
                    TestName: 'Get token for the \'JENNIFER\' managers which has the \'FullPermissionGroup\' groups',
                    Url: '/system-api/test/token',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7060']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.u = 'JENNIFER';
                        body.p = '101';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['jenniToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 2140,
                    Id: '222',
                    TestName: 'Use system API \'get-table-meta\' with CHIS user',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mongodb',
                        database: 'inventory',
                        collection: 'managers',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$admin_path", ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['chisToken'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(403);
                        expect(resp.errors[0].message).eql("User 'CHIS' with username 'CHIS' is not having access to this API '/api/system-api/test/get-table-meta'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2141,
                    Id: '223',
                    TestName: 'Use system API \'get-table-meta\' with JENIFFER user',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mongodb',
                        database: 'inventory',
                        collection: 'managers',
                    },
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$admin_path", ST.g.adminUser.apiPath);
                        test.Headers['x-am-user-authorization'] = this.temp['jenniToken'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 2142,
                    Id: '224',
                    TestName: 'Delete above \'get-table-meta\' system API setting',
                    Url: '/sites/system-api-settings/$id',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("$id", this.temp['getTableMetaSetting']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('GET_TABLE_META');`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'VALIDATEDATA',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 2143,
                    Id: '1',
                    TestName: 'Create Custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("dataIsValidOrNot");
                        expect(resp.data.path).eql("/dataIsValidOrNot");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['dataIsValidOrNotId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2144,
                    Id: '2',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.validDataForTable[0].type).eql("schemaKeyNotFound");
                        expect(resp.data.validDataForTable[1].type).eql("required");
                    `,
                    // @formatter:on
                },
                {
                    No: 2145,
                    Id: '3',
                    TestName: 'update above Custom API',
                    Url: '/sites/functions/$admin_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1079']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_id', this.temp['dataIsValidOrNotId']);
                        body._id= this.temp['dataIsValidOrNotId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['dataIsValidOrNotId']);`,
                    // @formatter:on
                },
                {
                    No: 2146,
                    Id: '4',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    Body: {
                        instance: 'mysql_8',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("validDataOfTable");`,
                    // @formatter:on
                },
                {
                    No: 2151,
                    Id: '21',
                    TestName: 'update above Custom API',
                    Url: '/sites/functions/$admin_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_id', this.temp['dataIsValidOrNotId']);
                        body._id= this.temp['dataIsValidOrNotId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['dataIsValidOrNotId']);`,
                    // @formatter:on
                },
                {
                    No: 2152,
                    Id: '22',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    Body: {
                        instance: 'postgresql',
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
                        expect(resp.data.validDataForTable[0].type).eql("schemaKeyNotFound");
                        expect(resp.data.validDataForTable[1].type).eql("required");
                    `,
                    // @formatter:on
                },
                {
                    No: 2153,
                    Id: '23',
                    TestName: 'update above Custom API',
                    Url: '/sites/functions/$admin_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1079']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_id', this.temp['dataIsValidOrNotId']);
                        body._id= this.temp['dataIsValidOrNotId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['dataIsValidOrNotId']);`,
                    // @formatter:on
                },
                {
                    No: 2154,
                    Id: '24',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    Body: {
                        instance: 'postgresql',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("validDataOfTable");`,
                    // @formatter:on
                },
                {
                    No: 2155,
                    Id: '31',
                    TestName: 'update above Custom API',
                    Url: '/sites/functions/$admin_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_id', this.temp['dataIsValidOrNotId']);
                        body._id= this.temp['dataIsValidOrNotId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['dataIsValidOrNotId']);`,
                    // @formatter:on
                },
                {
                    No: 2156,
                    Id: '32',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    Body: {
                        instance: 'mariadb',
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
                        expect(resp.data.validDataForTable[0].type).eql("schemaKeyNotFound");
                        expect(resp.data.validDataForTable[1].type).eql("required");
                    `,
                    // @formatter:on
                },
                {
                    No: 2157,
                    Id: '33',
                    TestName: 'update above Custom API',
                    Url: '/sites/functions/$admin_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1079']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_id', this.temp['dataIsValidOrNotId']);
                        body._id= this.temp['dataIsValidOrNotId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['dataIsValidOrNotId']);`,
                    // @formatter:on
                },
                {
                    No: 2158,
                    Id: '34',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/dataIsValidOrNot',
                    Body: {
                        instance: 'mariadb',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("validDataOfTable");`,
                    // @formatter:on
                },
                {
                    No: 2163,
                    Id: '51',
                    TestName: 'Create Custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1082']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user= ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("getCustomersData");
                        expect(resp.data.path).eql("/getCustomersData");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['getCustomersDataId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2164,
                    Id: '52',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/getCustomersData',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql("Please provide valid 'fname' field with type 'string'.");
                        expect(resp.errors[1].message).eql("Please provide valid 'age' field with type 'number'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2165,
                    Id: '53',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/getCustomersData',
                    Body: {
                        fname: 'jigar',
                        age: 31,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid 'q1' field with type 'boolean'.");`,
                    // @formatter:on
                },
                {
                    No: 2166,
                    Id: '54',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/getCustomersData?q1=1',
                    Body: {
                        instance: 'mysql_8',
                        fname: 'jigar',
                        age: 10,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("getCustomersData");`,
                    // @formatter:on
                },
                {
                    No: 2169,
                    Id: '57',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/getCustomersData?q1=1',
                    Body: {
                        instance: 'mariadb',
                        fname: 'jigar',
                        age: 10,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("getCustomersData");`,
                    // @formatter:on
                },
                {
                    No: 2170,
                    Id: '58',
                    TestName: 'Use above custom api',
                    Url: '/custom-api/$admin_path/getCustomersData?q1=1',
                    Body: {
                        instance: 'postgresql',
                        fname: 'jigar',
                        age: 10,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql("getCustomersData");`,
                    // @formatter:on
                },
                {
                    No: 2171,
                    Id: '59',
                    TestName: 'isValidDataForCustomAPI\' Method using for schemaKeyNotFound, required, invalidValue, min, max in BODY and QUERY_PARAMS',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("reqBodySchemaAndReqQueryParametersSchemaValidations");`,
                    // @formatter:on
                },
                {
                    No: 2172,
                    Id: '60',
                    TestName: 'Use above custom api without given body and queryparams',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("required");
                        expect(resp.errors[0].field).eql("name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide valid 'name' field with type 'string'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2173,
                    Id: '61',
                    TestName: 'Use above custom api, give \'name\' in body',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    Body: {
                        name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("required");
                        expect(resp.errors[0].field).eql("q1");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide valid 'q1' field with type 'number'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2174,
                    Id: '62',
                    TestName: 'Use above custom api, give wrong value of queryParam',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    QueryParams: {
                        q1: 'Bhavesh',
                    },
                    Body: {
                        name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("q1");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("'Bhavesh' is not a valid number for key 'q1'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2175,
                    Id: '63',
                    TestName: 'Use above custom api, give wrong key_name of queryParam',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    QueryParams: {
                        q2: 'Bhavesh',
                    },
                    Body: {
                        name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].field).eql("q2");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Property not found in schema for key 'q2'.");
                        expect(resp.errors[1].type).eql("required");
                        expect(resp.errors[1].field).eql("q1");
                        expect(resp.errors[1].code).eql(400);
                        expect(resp.errors[1].message).eql("Please provide valid 'q1' field with type 'number'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2176,
                    Id: '64',
                    TestName: 'Use above custom api, give wrong key_name of body',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    Body: {
                        first_name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].field).eql("first_name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Property not found in schema for key 'first_name'.");
                        expect(resp.errors[1].type).eql("required");
                        expect(resp.errors[1].field).eql("name");
                        expect(resp.errors[1].code).eql(400);
                        expect(resp.errors[1].message).eql("Please provide valid 'name' field with type 'string'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2177,
                    Id: '65',
                    TestName: 'Use above custom api, give key \'name\' wrong type of value',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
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
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("name should be array in schema as data is in array.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2178,
                    Id: '66',
                    TestName: 'Use above custom api, give \'min\' value error',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    QueryParams: {
                        q1: 2,
                    },
                    Body: {
                        name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("min");
                        expect(resp.errors[0].field).eql("q1");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide minimum '5' for 'q1' field.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2179,
                    Id: '66',
                    TestName: 'Use above custom api, give \'max\' value error',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    QueryParams: {
                        q1: 1000,
                    },
                    Body: {
                        name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("max");
                        expect(resp.errors[0].field).eql("q1");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("Please provide maximum '999' for 'q1' field.");
                    `,
                    // @formatter:on
                },
                {
                    No: 2180,
                    Id: '67',
                    TestName: 'Use above custom api, give correct value of BODY, QUERY_PARAM',
                    Url: '/custom-api/$admin_path/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    QueryParams: {
                        q1: 99,
                    },
                    Body: {
                        name: 'bhavesh',
                    },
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
                    No: 2181,
                    Id: '68',
                    TestName: 'System API \'Is valid data for custom API\' with get multiple errors',
                    Url: '/system-api/$admin_path/is-valid-data-for-custom-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5012']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0][0].type).eql("schemaKeyNotFound");
                        expect(resp.data[0][0].field).eql("q1");
                        expect(resp.data[0][0].message).eql("Property not found in schema for key 'q1'.");
                        expect(resp.data[0][0].code).eql(400);
                        expect(resp.data[0][1].type).eql("required");
                        expect(resp.data[0][1].field).eql("name");
                        expect(resp.data[0][1].message).eql("Please provide valid 'name' field with type 'string'.");
                        expect(resp.data[0][1].code).eql(400);
                        expect(resp.data[1][0].type).eql("invalidValue");
                        expect(resp.data[1][0].field).eql("name");
                        expect(resp.data[1][0].message).eql("name should be array in schema as data is in array.");
                        expect(resp.data[1][0].code).eql(400);
                        expect(resp.data[2][0].type).eql("schemaKeyNotFound");
                        expect(resp.data[2][0].field).eql("name");
                        expect(resp.data[2][0].message).eql("Property not found in schema for key 'name'.");
                        expect(resp.data[2][0].code).eql(400);
                        expect(resp.data[2][1].type).eql("required");
                        expect(resp.data[2][1].field).eql("q1");
                        expect(resp.data[2][1].message).eql("Please provide valid 'q1' field with type 'number'.");
                        expect(resp.data[2][1].code).eql(400);
                        expect(resp.data[3][0].type).eql("invalidValue");
                        expect(resp.data[3][0].field).eql("q1");
                        expect(resp.data[3][0].message).eql("'Hello' is not a valid number for key 'q1'.");
                        expect(resp.data[3][0].code).eql(400);
                        expect(resp.data[4][0].type).eql("min");
                        expect(resp.data[4][0].field).eql("q1");
                        expect(resp.data[4][0].message).eql("Please provide minimum '5' for 'q1' field.");
                        expect(resp.data[4][0].code).eql(400);
                        expect(resp.data[5][0].type).eql("max");
                        expect(resp.data[5][0].field).eql("q1");
                        expect(resp.data[5][0].message).eql("Please provide maximum '999' for 'q1' field.");
                        expect(resp.data[5][0].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 2182,
                    Id: '69',
                    TestName: 'System API \'Is valid data for custom API\' get success result',
                    Url: '/system-api/$admin_path/is-valid-data-for-custom-api',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5013']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql([]);
                        expect(resp.data[1]).eql([]);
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
                    No: 2183,
                    Id: '1',
                    TestName: 'Create Dev User [Please provide name.]',
                    Url: '/sites/users',
                    Body: {
                        email: 'devcheck@temp.com',
                        password: 'deccheck',
                        user: '',
                        userType: 'DEVELOPER',
                        permissionMenu: {
                            isDashboard: true,
                            isRedisDashboard: true,
                            isInstances: true,
                            isCustomAPIs: true,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide name.');`,
                    // @formatter:on
                },
                {
                    No: 2184,
                    Id: '2',
                    TestName: 'Create Dev User [Please provide email.]',
                    Url: '/sites/users',
                    Body: {
                        name: 'devcheck0',
                        password: 'deccheck0',
                        user: '',
                        userType: 'DEVELOPER',
                        permissionMenu: {
                            isDashboard: true,
                            isRedisDashboard: true,
                            isInstances: true,
                            isCustomAPIs: true,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql('Please provide email.');

                    `,
                    // @formatter:on
                },
                {
                    No: 2185,
                    Id: '3',
                    TestName: 'Create Dev User [Please provide userType.]',
                    Url: '/sites/users',
                    Body: {
                        name: 'devcheck1',
                        email: 'devcheck1@example.com',
                        password: 'deccheck1',
                        user: '',
                        permissionMenu: {
                            isDashboard: true,
                            isRedisDashboard: true,
                            isInstances: true,
                            isCustomAPIs: true,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user= ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql('Please provide userType.');

                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
