import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'PRE HOOK',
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
                    TestName: 'Test cases from 1 to 91 are for ticket 341 Instance Schema APIs pre/post hook test',
                },
                {
                    TestName: 'SCHEMA_GET_ALL',
                },
                {
                    No: 2203,
                    Id: '1',
                    TestName: 'Set query param in prehook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1224']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2204,
                    Id: '2',
                    TestName: 'Call above Get_All API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 2205,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2206,
                    Id: '4',
                    TestName: 'Set new field in Posthook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1225']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2207,
                    Id: '5',
                    TestName: 'Call above Get_All API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].discount).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 2208,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2209,
                    Id: '7',
                    TestName: 'Set Pre/Posthook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1226']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2210,
                    Id: '8',
                    TestName: 'Call above Get_All API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].discount).eql(10);
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2211,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_ALL_STREAM',
                },
                {
                    No: 2212,
                    Id: '10',
                    TestName: 'Set query param in prehook in instance Schema API SCHEMA_GET_ALL_STREAM',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1224']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_ALL_STREAM"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2213,
                    Id: '11',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/stream?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 2214,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2215,
                    Id: '13',
                    TestName: 'Set new field in Posthook in instance Schema API SCHEMA_GET_ALL_STREAM',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1225']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_ALL_STREAM"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2216,
                    Id: '14',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/stream?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 2217,
                    Id: '15',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2218,
                    Id: '16',
                    TestName: 'Set Pre/Posthook in instance Schema API SCHEMA_GET_ALL_STREAM',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1226']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_ALL_STREAM"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2219,
                    Id: '17',
                    TestName: 'Call above API In Stream API we can not update the output.',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/stream?limit=1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 2220,
                    Id: '18',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_BY_ID',
                },
                {
                    No: 2221,
                    Id: '19',
                    TestName: 'Set param in prehook in instance Schema API SCHEMA_GET_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1227']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_BY_ID"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2222,
                    Id: '20',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/get-by-id/1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.keys('id','price');`,
                    // @formatter:on
                },
                {
                    No: 2223,
                    Id: '21',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2224,
                    Id: '22',
                    TestName: 'Set new field in Posthook in instance Schema API SCHEMA_GET_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1228']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_BY_ID"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2225,
                    Id: '23',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/get-by-id/1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.discount).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 2226,
                    Id: '24',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2227,
                    Id: '25',
                    TestName: 'Set Pre/Posthook in instance Schema API SCHEMA_GET_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1229']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_BY_ID"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2228,
                    Id: '26',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/get-by-id/1',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.discount).eql(10);
                        expect(resp.data).to.have.keys('id','category_id','discount');
                    `,
                    // @formatter:on
                },
                {
                    No: 2229,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_BULK_INSERT',
                },
                {
                    No: 2230,
                    Id: '28',
                    TestName: 'Set param in prehook in instance Schema API SCHEMA_POST_BULK_INSERT',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1230']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2231,
                    Id: '29',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/save-single-or-multiple',
                    Method: 'post',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addResponse.name).eql('Breti');
                        expect(resp.data.removeAdded.name).eql('Breti');
                    `,
                    // @formatter:on
                },
                {
                    No: 2232,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_MASTER_SAVE',
                },
                {
                    No: 2233,
                    Id: '31',
                    TestName: 'MY_SQL_8 Set param in pre/post hook in instance Schema API SCHEMA_MASTER_SAVE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1231']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2234,
                    Id: '32',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/master-save',
                    Method: 'post',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addResponse.name).eql('Breti');
                        expect(resp.data.removeAdded.name).eql('Breti');
                    `,
                    // @formatter:on
                },
                {
                    No: 2235,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2239,
                    Id: '37',
                    TestName: 'MONGODB Set param in pre/post hook in instance Schema API SCHEMA_MASTER_SAVE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1232']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2240,
                    Id: '38',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/master-save',
                    Method: 'post',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addResponse.name).eql('Breti');
                        expect(resp.data.removeAdded.name).eql('Breti');
                    `,
                    // @formatter:on
                },
                {
                    No: 2241,
                    Id: '39',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2242,
                    Id: '40',
                    TestName: 'MARIADB Set param in pre/post hook in instance Schema API SCHEMA_MASTER_SAVE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1231']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2243,
                    Id: '41',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/master-save',
                    Method: 'post',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addResponse.name).eql('Breti');
                        expect(resp.data.removeAdded.name).eql('Breti');
                    `,
                    // @formatter:on
                },
                {
                    No: 2244,
                    Id: '42',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2245,
                    Id: '43',
                    TestName: 'POSTGRESQL Set param in pre/post hook in instance Schema API SCHEMA_MASTER_SAVE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1232']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2246,
                    Id: '44',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/master-save',
                    Method: 'post',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addResponse.name).eql('Breti');
                        expect(resp.data.removeAdded.name).eql('Breti');
                    `,
                    // @formatter:on
                },
                {
                    No: 2247,
                    Id: '45',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_ARRAY_OPERATIONS',
                },
                {
                    No: 2251,
                    Id: '49',
                    TestName: 'Set pre/post hook in instance Schema API SCHEMA_ARRAY_OPERATIONS',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1233']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2252,
                    Id: '50',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.age).eql(2222);
                        expect(resp.data.birth_year).eql(1111);
                    `,
                    // @formatter:on
                },
                {
                    No: 2253,
                    Id: '51',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID',
                },
                {
                    No: 2254,
                    Id: '52',
                    TestName: 'MongoDB use pre/post hook in instance Schema API SCHEMA_PUT_UPDATE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1234']();`,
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
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2255,
                    Id: '53',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/CHRISTIAN/first_name',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql("CHRISTIAN");
                        expect(resp.data.phone).eql(1987654321);
                        expect(resp.data.oldPhone).eql(894631216);
                    `,
                    // @formatter:on
                },
                {
                    No: 2256,
                    Id: '54',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2257,
                    Id: '55',
                    TestName: 'MYSQL8 use pre/post hook in instance Schema API SCHEMA_PUT_UPDATE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1234']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2258,
                    Id: '56',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/CHRISTIAN/first_name',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql("CHRISTIAN");
                        expect(resp.data.phone).eql(1987654321);
                        expect(resp.data.oldPhone).eql(894631216);
                    `,
                    // @formatter:on
                },
                {
                    No: 2259,
                    Id: '57',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2260,
                    Id: '58',
                    TestName: 'MARIADB use pre/post hook in instance Schema API SCHEMA_PUT_UPDATE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1234']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2261,
                    Id: '59',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/CHRISTIAN/first_name',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.have.any.key('oldPhone');
                        expect(resp.data.phone).eql(1987654321);
                    `,
                    // @formatter:on
                },
                {
                    No: 2262,
                    Id: '60',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2263,
                    Id: '61',
                    TestName: 'POSTGRESQL use pre/post hook in instance Schema API SCHEMA_PUT_UPDATE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1234']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2264,
                    Id: '62',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/CHRISTIAN/first_name',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql("CHRISTIAN");
                        expect(resp.data.phone).eql(1987654321);
                        expect(resp.data.oldPhone).eql(894631216);
                    `,
                    // @formatter:on
                },
                {
                    No: 2265,
                    Id: '63',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_UPDATE_MANY',
                },
                {
                    No: 2272,
                    Id: '71',
                    TestName: 'MongoDB use pre/post hook in instance Schema API SCHEMA_UPDATE_MANY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1235']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2273,
                    Id: '72',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/update-many',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getData.name).eql('Sita');
                        expect(resp.data.response.updatedRowsCount).eql(1);
                        expect(resp.data.removeData.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2274,
                    Id: '73',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2275,
                    Id: '74',
                    TestName: 'MYSQL8 use pre/post hook in instance Schema API SCHEMA_UPDATE_MANY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1235']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName= ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2276,
                    Id: '75',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/update-many',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getData.name).eql('Sita');
                        expect(resp.data.response.updatedRowsCount).eql(1);
                        expect(resp.data.removeData.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2277,
                    Id: '76',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2278,
                    Id: '77',
                    TestName: 'MARIADB use pre/post hook in instance Schema API SCHEMA_UPDATE_MANY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1235']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName=ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2279,
                    Id: '78',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/update-many',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getData.name).eql('Sita');
                        expect(resp.data.response.updatedRowsCount).eql(1);
                        expect(resp.data.removeData.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2280,
                    Id: '79',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    No: 2281,
                    Id: '80',
                    TestName: 'POSTGRESQL use pre/post hook in instance Schema API SCHEMA_UPDATE_MANY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1235']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2282,
                    Id: '81',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/update-many',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getData.name).eql('Sita');
                        expect(resp.data.response.updatedRowsCount).eql(1);
                        expect(resp.data.removeData.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2283,
                    Id: '82',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_PUT_REPLACE_BY_ID',
                },
                {
                    No: 2290,
                    Id: '89',
                    TestName: 'MongoDB use pre/post hook in instance Schema API SCHEMA_PUT_REPLACE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1238']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.preHooks[0].hookCode = body.preHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                        body.postHooks[0].hookCode = body.postHooks[0].hookCode.replace('$instance', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2291,
                    Id: '90',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/replace-by-id/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2292,
                    Id: '91',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: '1,2 test cases are for ticket 341',
                },
                {
                    No: 2293,
                    Id: '1',
                    TestName: 'Save custom API with 30 Prehooks and 30 Posthooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1242']();`,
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
                        expect(resp.data.path).eql("/multiplePrePostHooks");
                        expect(resp.data.name).eql("multiplePrePostHooks");
                    `,
                    // @formatter:on
                },
                {
                    No: 2294,
                    Id: '2',
                    TestName: 'Test above API',
                    Url: '/custom-api/$admin_path/multiplePrePostHooks',
                    Body: {},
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
                        expect(resp.data.postHookArr.length).eql(30);
                        expect(resp.data.preHookArr.length).eql(30);
                        let seconds = (resp.meta.executionTime).slice(0,-1);
                        expect(parseInt(seconds)).to.not.be.above(350);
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
                    TestName: 'Test cases from 1 to 27 are for ticket 347, 341 Instance Schema APIs pre/post hook test',
                },
                {
                    TestName: 'SCHEMA_GET_ALL',
                },
                {
                    No: 2295,
                    Id: '1',
                    TestName: 'Set error in prehook and the main GetAll API will not running after getting error in prehook, Instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2296,
                    Id: '2',
                    TestName: 'Call above Get_All API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products?limit=1',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2297,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_ALL_STREAM',
                },
                {
                    No: 2298,
                    Id: '4',
                    TestName: 'Set error in prehook and the main GetAllStream API will not running after getting error in prehook, instance Schema API SCHEMA_GET_ALL_STREAM',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_ALL_STREAM"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2299,
                    Id: '5',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/stream?limit=1',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2300,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_BY_ID',
                },
                {
                    No: 2301,
                    Id: '7',
                    TestName: 'Set error in prehook and the main GetById API will not running after getting error in prehook, Instance Schema API SCHEMA_GET_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_BY_ID"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2302,
                    Id: '8',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/get-by-id/',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2303,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_BULK_INSERT',
                },
                {
                    No: 2304,
                    Id: '10',
                    TestName: 'Set error in prehook and the main BulkInsert API will not running after getting error in prehook, Instance Schema API SCHEMA_POST_BULK_INSERT',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2305,
                    Id: '11',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/save-single-or-multiple',
                    Method: 'post',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2306,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_MASTER_SAVE',
                },
                {
                    No: 2307,
                    Id: '13',
                    TestName: 'Set error in prehook and the main MasterSave API will not running after getting error in prehook, Instance Schema API SCHEMA_MASTER_SAVE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_MASTER_SAVE";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2308,
                    Id: '14',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/master-save',
                    Method: 'post',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2309,
                    Id: '15',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_ARRAY_OPERATIONS',
                },
                {
                    No: 2310,
                    Id: '16',
                    TestName: 'Set error in pre hook in instance Schema API SCHEMA_ARRAY_OPERATIONS',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                        body.apiId = "SCHEMA_ARRAY_OPERATIONS";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2311,
                    Id: '17',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2312,
                    Id: '18',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID',
                },
                {
                    No: 2313,
                    Id: '19',
                    TestName: 'MongoDB add error in prehook in instance Schema API SCHEMA_PUT_UPDATE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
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
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2314,
                    Id: '20',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/',
                    Method: 'put',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2315,
                    Id: '21',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_UPDATE_MANY',
                },
                {
                    No: 2316,
                    Id: '22',
                    TestName: 'MongoDB add error pre hook in instance Schema API SCHEMA_UPDATE_MANY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_UPDATE_MANY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2317,
                    Id: '23',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/update-many',
                    Method: 'put',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2318,
                    Id: '24',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_PUT_REPLACE_BY_ID',
                },
                {
                    No: 2319,
                    Id: '25',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_PUT_REPLACE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_PUT_REPLACE_BY_ID";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2320,
                    Id: '26',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/replace-by-id/',
                    Method: 'put',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2321,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID',
                },
                {
                    No: 2322,
                    Id: '28',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_DEL_DELETE_BY_ID',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2323,
                    Id: '29',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2324,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_QUERY',
                },
                {
                    No: 2325,
                    Id: '31',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_QUERY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2326,
                    Id: '32',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/query',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2327,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_QUERY_STREAM',
                },
                {
                    No: 2328,
                    Id: '34',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_QUERY_STREAM',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2329,
                    Id: '35',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/query-stream',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2330,
                    Id: '36',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_QUERY_DELETE',
                },
                {
                    No: 2331,
                    Id: '37',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_QUERY_DELETE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2332,
                    Id: '38',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/query/delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2333,
                    Id: '39',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_AGGREGATE',
                },
                {
                    No: 2334,
                    Id: '40',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_AGGREGATE',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1241']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_AGGREGATE";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2335,
                    Id: '41',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/aggregate',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2336,
                    Id: '42',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_COUNT',
                },
                {
                    No: 2337,
                    Id: '43',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_COUNT',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_COUNT";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2338,
                    Id: '44',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/count',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2339,
                    Id: '45',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_GET_DISTINCT',
                },
                {
                    No: 2340,
                    Id: '46',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_GET_DISTINCT',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_GET_DISTINCT";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2341,
                    Id: '47',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/distinct//?find=',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2342,
                    Id: '48',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
                {
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY',
                },
                {
                    No: 2343,
                    Id: '49',
                    TestName: 'MongoDB add error in pre hook instance Schema API SCHEMA_POST_DISTINCT_QUERY',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1240']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "products";
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2344,
                    Id: '50',
                    TestName: 'Call above API',
                    Url: '/schema/$admin_path/$instance_name/inventory/products/distinct//',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql('set_output');
                        expect(resp.errors[0].message).eql('This is error.');
                    `,
                    // @formatter:on
                },
                {
                    No: 2345,
                    Id: '51',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id_prehook']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id_prehook'];`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
