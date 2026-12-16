import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'WARNINGS ERRORS',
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
                    TestName: '1 to 6 for ticket 233',
                },
                {
                    No: 2346,
                    Id: '1',
                    TestName: 'Save Custom api with warnings',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1202']();`,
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
                        expect(resp.data.path).eql("/testWarnings");
                        expect(resp.data.name).eql("testWarnings");
                    `,
                    // @formatter:on
                },
                {
                    No: 2347,
                    Id: '2',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/testWarnings',
                    StatusCode: 200,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hello).eql('world');
                        expect(resp.success).eql(false);
                        expect(resp.statusCode).eql(200);
                        expect(resp.errors[0].code).eql(555);
                        expect(resp.errors[0].message).eql('Message from Errors!');
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('Message from Warnings!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2348,
                    Id: '3',
                    TestName: 'Save Custom api with multiple different warnings',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1203']();`,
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
                        expect(resp.data.path).eql("/testMultipleWarnings");
                        expect(resp.data.name).eql("testMultipleWarnings");
                    `,
                    // @formatter:on
                },
                {
                    No: 2349,
                    Id: '4',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/testMultipleWarnings',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hello).eql('world');
                        expect(resp.success).eql(true);
                        expect(resp.statusCode).eql(200);
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('Message from Warnings 1!');
                        expect(resp.warnings[1].message).eql('Message from Warnings 2!');
                        expect(resp.warnings[2].code).eql(403);
                        expect(resp.warnings[3]).eql({});
                    `,
                    // @formatter:on
                },
                {
                    No: 2350,
                    Id: '5',
                    TestName: 'The execution of code will stop after throw the error',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1204']();`,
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
                        expect(resp.data.path).eql("/throwErrorAndBreakExecution");
                        expect(resp.data.name).eql("throwErrorAndBreakExecution");
                    `,
                    // @formatter:on
                },
                {
                    No: 2351,
                    Id: '6',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/throwErrorAndBreakExecution',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.not.have.key('hello');
                        expect(resp.data).to.have.keys( [ 'customers', 'products' ]);
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('Message from Errors!');
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('Message from Warnings!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2352,
                    Id: '5A',
                    TestName: 'The execution of code will not stop if we just set errors',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1220']();`,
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
                        expect(resp.data.path).eql("/setErrorAndContinueExecution");
                        expect(resp.data.name).eql("setErrorAndContinueExecution");
                    `,
                    // @formatter:on
                },
                {
                    No: 2353,
                    Id: '6A',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/setErrorAndContinueExecution',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is error!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2354,
                    Id: '5B',
                    TestName: 'Set errors in prehook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1221']();`,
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
                        expect(resp.data.path).eql("/setErrorInPreHook");
                        expect(resp.data.name).eql("setErrorInPreHook");
                    `,
                    // @formatter:on
                },
                {
                    No: 2355,
                    Id: '6B',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/setErrorInPreHook',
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
                        expect(resp.errors[0].message).eql('This is error!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2356,
                    Id: '5C',
                    TestName: 'Set errors in posthook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1222']();`,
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
                        expect(resp.data.path).eql("/setErrorInPostHook");
                        expect(resp.data.name).eql("setErrorInPostHook");
                    `,
                    // @formatter:on
                },
                {
                    No: 2357,
                    Id: '6C',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/setErrorInPostHook',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is error!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2358,
                    Id: '5D',
                    TestName: 'Set errors in Pre/Post hook, post hook will not run if we set error in pre hook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1223']();`,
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
                        expect(resp.data.path).eql("/setErrorInPrePostHook");
                        expect(resp.data.name).eql("setErrorInPrePostHook");
                    `,
                    // @formatter:on
                },
                {
                    No: 2359,
                    Id: '6D',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/setErrorInPrePostHook',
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
                        expect(resp.errors[0].message).eql('This is error!');
                    `,
                    // @formatter:on
                },
                {
                    TestName: '7 to 15 Instance Schema API pre/post hook warnings test',
                },
                {
                    No: 2360,
                    Id: '7',
                    TestName: 'Set warning in prehook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1205']();`,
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2361,
                    Id: '8',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2362,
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
                    No: 2363,
                    Id: '10',
                    TestName: 'Set warning in posthook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1206']();`,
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2364,
                    Id: '11',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2365,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2366,
                    Id: '13',
                    TestName: 'Set warning in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2367,
                    Id: '14',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2368,
                    Id: '15',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '16 to 24 Instance Gen API pre/post hook warnings test',
                },
                {
                    No: 2369,
                    Id: '16',
                    TestName: 'Set warning in prehook in instance Gen API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1205']();`,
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
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2370,
                    Id: '17',
                    TestName: 'Get above Gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2371,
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
                    No: 2372,
                    Id: '19',
                    TestName: 'Set warning in posthook in instance Gen API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1206']();`,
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
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2373,
                    Id: '20',
                    TestName: 'Get above Gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2374,
                    Id: '21',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2375,
                    Id: '22',
                    TestName: 'Set warning in pre and posthook in instance Gen API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName= ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2376,
                    Id: '23',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2377,
                    Id: '24',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '25 to 33 System API pre/post hook warnings test',
                },
                {
                    No: 2378,
                    Id: '25',
                    TestName: 'Set warning in prehook the Get_table_meta system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1208']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2379,
                    Id: '26',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2380,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2381,
                    Id: '28',
                    TestName: 'Set warning in posthook the Get_table_meta system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1209']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2382,
                    Id: '29',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2383,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2384,
                    Id: '31',
                    TestName: 'Set warning in pre and posthook in instance Gen API Get_table_metadata to check override posthook on prehook',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1210']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2385,
                    Id: '32',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from Post hook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2386,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '34 to 42 Test Errors in Instance schema APIs',
                },
                {
                    No: 2387,
                    Id: '34',
                    TestName: 'Set errors in prehook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1211']();`,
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2388,
                    Id: '35',
                    TestName: 'Get above schema API response with errors',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2389,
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
                    No: 2390,
                    Id: '37',
                    TestName: 'Set errors in posthook in instance Schema API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1212']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName= ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2391,
                    Id: '38',
                    TestName: 'Get above schema API response with errors',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2392,
                    Id: '39',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2393,
                    Id: '40',
                    TestName: 'Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook, Here when Prehook run and got an error all the remaining execution will stop so PostHook did not override on PreHook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2394,
                    Id: '41',
                    TestName: 'Get above schema API response with errors',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2395,
                    Id: '42',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '43 to 51 Instance Gen API pre/post hook errors test',
                },
                {
                    No: 2396,
                    Id: '43',
                    TestName: 'Set errors in prehook in instance Gen API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1214']();`,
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
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id_prehook'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2397,
                    Id: '44',
                    TestName: 'Get above Gen API response with errors',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2398,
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
                    No: 2399,
                    Id: '46',
                    TestName: 'Set errors in posthook in instance Gen API Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1215']();`,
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
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2400,
                    Id: '47',
                    TestName: 'Get above Gen API response with errors',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2401,
                    Id: '48',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2402,
                    Id: '49',
                    TestName: 'Set errors in pre and posthook in instance Gen API Get_all to check override posthook on prehook, Here in errors posthooks does not override',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1216']();`,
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
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2403,
                    Id: '50',
                    TestName: 'Get above schema API response with errors',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2404,
                    Id: '51',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '52 to 60 System API pre/post hook errors test',
                },
                {
                    No: 2405,
                    Id: '52',
                    TestName: 'Set errors in prehook the Get_table_meta system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1217']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2406,
                    Id: '53',
                    TestName: 'Get above schema API response with errors',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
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
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2407,
                    Id: '54',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2408,
                    Id: '55',
                    TestName: 'Set errors in posthook the Get_table_meta system API',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1218']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2409,
                    Id: '56',
                    TestName: 'Get above schema API response with errors',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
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
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2410,
                    Id: '57',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2411,
                    Id: '58',
                    TestName: 'Set errors in pre and posthook in instance Gen API Get_table_metadata to check override posthook on prehook, Here override is not supported',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1219']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GET_TABLE_META_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2412,
                    Id: '59',
                    TestName: 'Get above schema API response with errors',
                    Url: '/system-api/$admin_path/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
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
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2413,
                    Id: '60',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['GET_TABLE_META_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['GET_TABLE_META_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['GET_TABLE_META_instance_setting_id'];`,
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
                    TestName: 'MONGODB All Instance Schema API pre/post hook warnings test',
                },
                {
                    No: 2414,
                    Id: '1',
                    TestName: 'Set warning in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2415,
                    Id: '2',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2416,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2417,
                    Id: '4',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2418,
                    Id: '5',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2419,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2420,
                    Id: '7',
                    TestName: 'SCHEMA_GET_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2421,
                    Id: '8',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 2422,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2423,
                    Id: '10',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2424,
                    Id: '11',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2425,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2426,
                    Id: '13',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2427,
                    Id: '14',
                    TestName: 'SCHEMA_MASTER_SAVE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2428,
                    Id: '15',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2429,
                    Id: '16',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2430,
                    Id: '17',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2431,
                    Id: '18',
                    TestName: 'SCHEMA_UPDATE_MANY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2432,
                    Id: '19',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.updatedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2433,
                    Id: '20',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2434,
                    Id: '21',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2435,
                    Id: '22',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456708090,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.phone).eql(123456708090);
                    `,
                    // @formatter:on
                },
                {
                    No: 2436,
                    Id: '23',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2437,
                    Id: '24',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2438,
                    Id: '25',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2439,
                    Id: '26',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data._id).eql(this.temp['saved_data_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2440,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2441,
                    Id: '28',
                    TestName: 'SCHEMA_POST_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2442,
                    Id: '29',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2443,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2444,
                    Id: '31',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2445,
                    Id: '32',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2446,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2447,
                    Id: '34',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2448,
                    Id: '35',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2449,
                    Id: '36',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2450,
                    Id: '37',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2451,
                    Id: '38',
                    TestName: 'SCHEMA_POST_COUNT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2452,
                    Id: '39',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2453,
                    Id: '40',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2454,
                    Id: '41',
                    TestName: 'SCHEMA_GET_DISTINCT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2455,
                    Id: '42',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2456,
                    Id: '43',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2457,
                    Id: '44',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2458,
                    Id: '45',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2459,
                    Id: '46',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2460,
                    Id: '47',
                    TestName: 'SCHEMA_ARRAY_OPERATIONS Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_ARRAY_OPERATIONS";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2461,
                    Id: '48',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1245']();`,
                    // @formatter:on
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2462,
                    Id: '49',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2463,
                    Id: '50',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2464,
                    Id: '51',
                    TestName: 'SCHEMA_PUT_REPLACE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_REPLACE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2465,
                    Id: '52',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/replace-by-id/',
                    Method: 'put',
                    Body: {
                        first_name: 'BHAVESH',
                        last_name: 'KADIYA',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.first_name).eql('BHAVESH');
                        expect(resp.data.last_name).eql('KADIYA');
                    `,
                    // @formatter:on
                },
                {
                    No: 2466,
                    Id: '53',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2467,
                    Id: '54',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2468,
                    Id: '55',
                    TestName: 'SCHEMA_POST_AGGREGATE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_AGGREGATE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2469,
                    Id: '56',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/aggregate',
                    Body: [
                        {
                            $sample: {
                                size: 3,
                            },
                        },
                    ],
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 2470,
                    Id: '57',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'MONGODB All Instance GEN API pre/post hook warnings test',
                },
                {
                    No: 2471,
                    Id: '58',
                    TestName: 'Set warning in pre and posthook in instance GEN API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2472,
                    Id: '59',
                    TestName: 'Get above GEN API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2473,
                    Id: '60',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2474,
                    Id: '61',
                    TestName: 'GEN_GET_ALL_STREAM Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2475,
                    Id: '62',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2476,
                    Id: '63',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2477,
                    Id: '64',
                    TestName: 'GEN_GET_BY_ID Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2478,
                    Id: '65',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 2479,
                    Id: '66',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2480,
                    Id: '67',
                    TestName: 'GEN_POST_BULK_INSERT Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2481,
                    Id: '68',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2482,
                    Id: '69',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2483,
                    Id: '70',
                    TestName: 'Delete above saved customer data',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2484,
                    Id: '71',
                    TestName: 'GEN_MASTER_SAVE Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2485,
                    Id: '72',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2486,
                    Id: '73',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2487,
                    Id: '77',
                    TestName: 'Delete above saved customer data',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2488,
                    Id: '75',
                    TestName: 'GEN_UPDATE_MANY Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2489,
                    Id: '76',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.updatedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2490,
                    Id: '77',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2491,
                    Id: '78',
                    TestName: 'GEN_PUT_UPDATE_BY_ID Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2492,
                    Id: '79',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456789,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.phone).eql(123456789);
                    `,
                    // @formatter:on
                },
                {
                    No: 2493,
                    Id: '80',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2494,
                    Id: '81',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2495,
                    Id: '82',
                    TestName: 'GEN_DEL_DELETE_BY_ID Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2496,
                    Id: '83',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data._id).eql(this.temp['saved_data_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2497,
                    Id: '84',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2498,
                    Id: '85',
                    TestName: 'GEN_POST_QUERY Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2499,
                    Id: '86',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2500,
                    Id: '87',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2501,
                    Id: '88',
                    TestName: 'GEN_POST_QUERY_STREAM Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2502,
                    Id: '89',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2503,
                    Id: '90',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2504,
                    Id: '91',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2505,
                    Id: '92',
                    TestName: 'GEN_POST_QUERY_DELETE Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2506,
                    Id: '93',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2507,
                    Id: '94',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2508,
                    Id: '95',
                    TestName: 'GEN_POST_COUNT Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2509,
                    Id: '96',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2510,
                    Id: '97',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2511,
                    Id: '98',
                    TestName: 'GEN_GET_DISTINCT Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2512,
                    Id: '99',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2513,
                    Id: '100',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2514,
                    Id: '101',
                    TestName: 'GEN_POST_DISTINCT_QUERY Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2515,
                    Id: '102',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2516,
                    Id: '103',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2517,
                    Id: '104',
                    TestName: 'GEN_ARRAY_OPERATIONS Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_ARRAY_OPERATIONS";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2518,
                    Id: '105',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1245']();`,
                    // @formatter:on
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                },
                {
                    No: 2519,
                    Id: '106',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2520,
                    Id: '107',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2521,
                    Id: '108',
                    TestName: 'GEN_PUT_REPLACE_BY_ID Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_PUT_REPLACE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2522,
                    Id: '109',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/replace-by-id/',
                    Method: 'put',
                    Body: {
                        first_name: 'BHAVESH',
                        last_name: 'KADIYA',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.first_name).eql('BHAVESH');
                        expect(resp.data.last_name).eql('KADIYA');
                    `,
                    // @formatter:on
                },
                {
                    No: 2523,
                    Id: '110',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2524,
                    Id: '111',
                    TestName: 'Delete above saved customer data',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2525,
                    Id: '112',
                    TestName: 'GEN_POST_AGGREGATE Set warning in pre and posthook in instance gen API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_AGGREGATE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2526,
                    Id: '113',
                    TestName: 'Get above gen API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/aggregate',
                    Body: [
                        {
                            $sample: {
                                size: 3,
                            },
                        },
                    ],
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 2527,
                    Id: '114',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'MONGODB All Instance SCHEMA API pre/post hook Errors test',
                },
                {
                    No: 2528,
                    Id: '115',
                    TestName: 'SCHEMA_GET_ALL Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2529,
                    Id: '116',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2530,
                    Id: '117',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2531,
                    Id: '118',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2532,
                    Id: '119',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2533,
                    Id: '120',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2534,
                    Id: '121',
                    TestName: 'SCHEMA_GET_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2535,
                    Id: '122',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2536,
                    Id: '123',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2537,
                    Id: '124',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2538,
                    Id: '125',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2539,
                    Id: '126',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2540,
                    Id: '127',
                    TestName: 'SCHEMA_MASTER_SAVE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2541,
                    Id: '128',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2542,
                    Id: '129',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2543,
                    Id: '130',
                    TestName: 'SCHEMA_UPDATE_MANY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2544,
                    Id: '131',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2545,
                    Id: '132',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2546,
                    Id: '133',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2547,
                    Id: '134',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456789,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2548,
                    Id: '135',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2549,
                    Id: '136',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2550,
                    Id: '137',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2551,
                    Id: '138',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2552,
                    Id: '139',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2553,
                    Id: '140',
                    TestName: 'SCHEMA_POST_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2554,
                    Id: '141',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2555,
                    Id: '142',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2556,
                    Id: '143',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2557,
                    Id: '144',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2558,
                    Id: '145',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2559,
                    Id: '146',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9320060617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2560,
                    Id: '147',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2561,
                    Id: '148',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2562,
                    Id: '149',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2563,
                    Id: '150',
                    TestName: 'SCHEMA_POST_COUNT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2564,
                    Id: '151',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2565,
                    Id: '152',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2566,
                    Id: '153',
                    TestName: 'SCHEMA_GET_DISTINCT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2567,
                    Id: '154',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2568,
                    Id: '155',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2569,
                    Id: '156',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2570,
                    Id: '157',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2571,
                    Id: '158',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2572,
                    Id: '159',
                    TestName: 'SCHEMA_ARRAY_OPERATIONS Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_ARRAY_OPERATIONS";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2573,
                    Id: '160',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1245']();`,
                    // @formatter:on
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2574,
                    Id: '161',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2575,
                    Id: '162',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9326006617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2576,
                    Id: '163',
                    TestName: 'SCHEMA_PUT_REPLACE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_REPLACE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2577,
                    Id: '164',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/replace-by-id/',
                    Method: 'put',
                    Body: {
                        first_name: 'BHAVESH',
                        last_name: 'KADIYA',
                        phone: '9323369900',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2578,
                    Id: '165',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2579,
                    Id: '166',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2580,
                    Id: '167',
                    TestName: 'SCHEMA_POST_AGGREGATE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_AGGREGATE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2581,
                    Id: '168',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/aggregate',
                    Body: [
                        {
                            $sample: {
                                size: 3,
                            },
                        },
                    ],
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2582,
                    Id: '169',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'MONGODB All Instance GEN API pre/post hook Errors test',
                },
                {
                    No: 2583,
                    Id: '170',
                    TestName: 'GEN_GET_ALL Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2584,
                    Id: '171',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2585,
                    Id: '172',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2586,
                    Id: '173',
                    TestName: 'GEN_GET_ALL_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2587,
                    Id: '174',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/stream',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2588,
                    Id: '175',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2589,
                    Id: '176',
                    TestName: 'GEN_GET_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2590,
                    Id: '177',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2591,
                    Id: '178',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2592,
                    Id: '179',
                    TestName: 'GEN_POST_BULK_INSERT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2593,
                    Id: '180',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '101023369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2594,
                    Id: '181',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2595,
                    Id: '182',
                    TestName: 'GEN_MASTER_SAVE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2596,
                    Id: '183',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '2020369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2597,
                    Id: '184',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2598,
                    Id: '185',
                    TestName: 'GEN_UPDATE_MANY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2599,
                    Id: '186',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2600,
                    Id: '187',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2601,
                    Id: '188',
                    TestName: 'GEN_PUT_UPDATE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2602,
                    Id: '189',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456789,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2603,
                    Id: '190',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2604,
                    Id: '200',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '93233690607',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2605,
                    Id: '201',
                    TestName: 'GEN_DEL_DELETE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2606,
                    Id: '202',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2607,
                    Id: '203',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2608,
                    Id: '204',
                    TestName: 'GEN_POST_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2609,
                    Id: '205',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2610,
                    Id: '206',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2611,
                    Id: '207',
                    TestName: 'GEN_POST_QUERY_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2612,
                    Id: '208',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2613,
                    Id: '209',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2614,
                    Id: '210',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '93233980017',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2615,
                    Id: '211',
                    TestName: 'GEN_POST_QUERY_DELETE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2616,
                    Id: '212',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2617,
                    Id: '213',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2618,
                    Id: '214',
                    TestName: 'GEN_POST_COUNT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2619,
                    Id: '215',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2620,
                    Id: '216',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2621,
                    Id: '217',
                    TestName: 'GEN_GET_DISTINCT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2622,
                    Id: '218',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2623,
                    Id: '219',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2624,
                    Id: '220',
                    TestName: 'GEN_POST_DISTINCT_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2625,
                    Id: '221',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2626,
                    Id: '222',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2627,
                    Id: '223',
                    TestName: 'GEN_ARRAY_OPERATIONS Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_ARRAY_OPERATIONS";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "array_operation_tests";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2628,
                    Id: '224',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/array_operation_tests/array-operations',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1245']();`,
                    // @formatter:on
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2629,
                    Id: '225',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2630,
                    Id: '226',
                    TestName: 'Save new customer for below test case',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9320808617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2631,
                    Id: '227',
                    TestName: 'GEN_PUT_REPLACE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_PUT_REPLACE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2632,
                    Id: '228',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/replace-by-id/',
                    Method: 'put',
                    Body: {
                        first_name: 'BHAVESH',
                        last_name: 'KADIYA',
                        phone: '898950000',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2633,
                    Id: '229',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2634,
                    Id: '230',
                    TestName: 'Delete above saved customer data',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mongodb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2635,
                    Id: '231',
                    TestName: 'GEN_POST_AGGREGATE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "GEN_POST_AGGREGATE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mongodb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2636,
                    Id: '232',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/gen/$admin_path/$instance_name/inventory/customers/aggregate',
                    Body: [
                        {
                            $sample: {
                                size: 3,
                            },
                        },
                    ],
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2637,
                    Id: '233',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MYSQL',
            tabSettings: {
                ins: 'mysql_8',
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'MYSQL All Instance Schema API pre/post hook warnings test',
                },
                {
                    No: 2638,
                    Id: '1',
                    TestName: 'Set warning in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2639,
                    Id: '2',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2640,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2641,
                    Id: '4',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2642,
                    Id: '5',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2643,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2644,
                    Id: '7',
                    TestName: 'SCHEMA_GET_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2645,
                    Id: '8',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 2646,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2647,
                    Id: '10',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2648,
                    Id: '11',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2649,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2650,
                    Id: '13',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2651,
                    Id: '14',
                    TestName: 'SCHEMA_MASTER_SAVE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2652,
                    Id: '15',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2653,
                    Id: '16',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2654,
                    Id: '17',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2655,
                    Id: '18',
                    TestName: 'SCHEMA_UPDATE_MANY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2656,
                    Id: '19',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.updatedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2657,
                    Id: '20',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2658,
                    Id: '21',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2659,
                    Id: '22',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 10300605789,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.phone).eql(10300605789);
                    `,
                    // @formatter:on
                },
                {
                    No: 2660,
                    Id: '23',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2661,
                    Id: '24',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9800880017',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2662,
                    Id: '25',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2663,
                    Id: '26',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(this.temp['saved_data_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2664,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2665,
                    Id: '28',
                    TestName: 'SCHEMA_POST_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2666,
                    Id: '29',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2667,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2668,
                    Id: '31',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2669,
                    Id: '32',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2670,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2671,
                    Id: '34',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '90000069617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2672,
                    Id: '35',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2673,
                    Id: '36',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2674,
                    Id: '37',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2675,
                    Id: '38',
                    TestName: 'SCHEMA_POST_COUNT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2676,
                    Id: '39',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2677,
                    Id: '40',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2678,
                    Id: '41',
                    TestName: 'SCHEMA_GET_DISTINCT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2679,
                    Id: '42',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2680,
                    Id: '43',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2681,
                    Id: '44',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2682,
                    Id: '45',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2683,
                    Id: '46',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'MYSQL All Instance SCHEMA API pre/post hook Errors test',
                },
                {
                    No: 2684,
                    Id: '47',
                    TestName: 'SCHEMA_GET_ALL Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2685,
                    Id: '48',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2686,
                    Id: '49',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2687,
                    Id: '50',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2688,
                    Id: '51',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2689,
                    Id: '52',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2690,
                    Id: '53',
                    TestName: 'SCHEMA_GET_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2691,
                    Id: '54',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2692,
                    Id: '55',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2693,
                    Id: '56',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2694,
                    Id: '57',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '90000007',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2695,
                    Id: '58',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2696,
                    Id: '59',
                    TestName: 'SCHEMA_MASTER_SAVE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2697,
                    Id: '60',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '870000617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2698,
                    Id: '61',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2699,
                    Id: '62',
                    TestName: 'SCHEMA_UPDATE_MANY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2700,
                    Id: '63',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2701,
                    Id: '64',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2702,
                    Id: '65',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2703,
                    Id: '66',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456789,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2704,
                    Id: '67',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2705,
                    Id: '68',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '60508090',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2706,
                    Id: '69',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2707,
                    Id: '70',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2708,
                    Id: '71',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2709,
                    Id: '72',
                    TestName: 'SCHEMA_POST_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2710,
                    Id: '73',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2711,
                    Id: '74',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2712,
                    Id: '75',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2713,
                    Id: '76',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2714,
                    Id: '77',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2715,
                    Id: '78',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '7123001000',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2716,
                    Id: '79',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2717,
                    Id: '80',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2718,
                    Id: '81',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2719,
                    Id: '82',
                    TestName: 'SCHEMA_POST_COUNT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2720,
                    Id: '83',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2721,
                    Id: '84',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2722,
                    Id: '85',
                    TestName: 'SCHEMA_GET_DISTINCT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2723,
                    Id: '86',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2724,
                    Id: '87',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2725,
                    Id: '88',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2726,
                    Id: '89',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2727,
                    Id: '90',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MARIADB',
            tabSettings: {
                ins: 'mariadb',
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'MARIADB All Instance Schema API pre/post hook warnings test',
                },
                {
                    No: 2728,
                    Id: '1',
                    TestName: 'Set warning in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2729,
                    Id: '2',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2730,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2731,
                    Id: '4',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2732,
                    Id: '5',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2733,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2734,
                    Id: '7',
                    TestName: 'SCHEMA_GET_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2735,
                    Id: '8',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 2736,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2737,
                    Id: '10',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2738,
                    Id: '11',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2739,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2740,
                    Id: '13',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2741,
                    Id: '14',
                    TestName: 'SCHEMA_MASTER_SAVE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2742,
                    Id: '15',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2743,
                    Id: '16',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2744,
                    Id: '17',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2745,
                    Id: '18',
                    TestName: 'SCHEMA_UPDATE_MANY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2746,
                    Id: '19',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.updatedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2747,
                    Id: '20',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2748,
                    Id: '21',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2749,
                    Id: '22',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 12305056090,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.phone).eql(12305056090);
                    `,
                    // @formatter:on
                },
                {
                    No: 2750,
                    Id: '23',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2751,
                    Id: '24',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2752,
                    Id: '25',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2753,
                    Id: '26',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(this.temp['saved_data_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2754,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2755,
                    Id: '28',
                    TestName: 'SCHEMA_POST_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2756,
                    Id: '29',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2757,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2758,
                    Id: '31',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2759,
                    Id: '32',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2760,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2761,
                    Id: '34',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2762,
                    Id: '35',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2763,
                    Id: '36',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2764,
                    Id: '37',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2765,
                    Id: '38',
                    TestName: 'SCHEMA_POST_COUNT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2766,
                    Id: '39',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2767,
                    Id: '40',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2768,
                    Id: '41',
                    TestName: 'SCHEMA_GET_DISTINCT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2769,
                    Id: '42',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2770,
                    Id: '43',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2771,
                    Id: '44',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2772,
                    Id: '45',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2773,
                    Id: '46',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'MARIADB All Instance SCHEMA API pre/post hook Errors test',
                },
                {
                    No: 2774,
                    Id: '47',
                    TestName: 'SCHEMA_GET_ALL Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2775,
                    Id: '48',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2776,
                    Id: '49',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2777,
                    Id: '50',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2778,
                    Id: '51',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2779,
                    Id: '52',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2780,
                    Id: '53',
                    TestName: 'SCHEMA_GET_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2781,
                    Id: '54',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2782,
                    Id: '55',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2783,
                    Id: '56',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2784,
                    Id: '57',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2785,
                    Id: '58',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2786,
                    Id: '59',
                    TestName: 'SCHEMA_MASTER_SAVE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2787,
                    Id: '60',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2788,
                    Id: '61',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2789,
                    Id: '62',
                    TestName: 'SCHEMA_UPDATE_MANY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2790,
                    Id: '63',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 987654312,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2791,
                    Id: '64',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2792,
                    Id: '65',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2793,
                    Id: '66',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 123456789,
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2794,
                    Id: '67',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2795,
                    Id: '68',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9323369617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2796,
                    Id: '69',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2797,
                    Id: '70',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2798,
                    Id: '71',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2799,
                    Id: '72',
                    TestName: 'SCHEMA_POST_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2800,
                    Id: '73',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2801,
                    Id: '74',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2802,
                    Id: '75',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2803,
                    Id: '76',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2804,
                    Id: '77',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2805,
                    Id: '78',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '9000019617',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.mariadb.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2806,
                    Id: '79',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2807,
                    Id: '80',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2808,
                    Id: '81',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2809,
                    Id: '82',
                    TestName: 'SCHEMA_POST_COUNT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2810,
                    Id: '83',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2811,
                    Id: '84',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2812,
                    Id: '85',
                    TestName: 'SCHEMA_GET_DISTINCT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2813,
                    Id: '86',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2814,
                    Id: '87',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2815,
                    Id: '88',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2816,
                    Id: '89',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2817,
                    Id: '90',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'POSTGRESQL',
            tabSettings: {
                ins: 'postgresql',
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'POSTGRESQL All Instance Schema API pre/post hook warnings test',
                },
                {
                    No: 2908,
                    Id: '1',
                    TestName: 'Set warning in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2909,
                    Id: '2',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2910,
                    Id: '3',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2911,
                    Id: '4',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2912,
                    Id: '5',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2913,
                    Id: '6',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2914,
                    Id: '7',
                    TestName: 'SCHEMA_GET_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2915,
                    Id: '8',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 2916,
                    Id: '9',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2917,
                    Id: '10',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2918,
                    Id: '11',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005891',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2919,
                    Id: '12',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2920,
                    Id: '13',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2921,
                    Id: '14',
                    TestName: 'SCHEMA_MASTER_SAVE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2922,
                    Id: '15',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005892',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2923,
                    Id: '16',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2924,
                    Id: '17',
                    TestName: 'Delete above saved customer data',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).eql(this.temp['saved_data_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2925,
                    Id: '18',
                    TestName: 'SCHEMA_UPDATE_MANY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2926,
                    Id: '19',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 200005893,
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.updatedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2927,
                    Id: '20',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2928,
                    Id: '21',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2929,
                    Id: '22',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 200005894,
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.phone).eql(200005894);
                    `,
                    // @formatter:on
                },
                {
                    No: 2930,
                    Id: '23',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2931,
                    Id: '24',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005895',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data.customer_id;`,
                    // @formatter:on
                },
                {
                    No: 2932,
                    Id: '25',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2933,
                    Id: '26',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.customer_id).eql(this.temp['saved_data_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2934,
                    Id: '27',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2935,
                    Id: '28',
                    TestName: 'SCHEMA_POST_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2936,
                    Id: '29',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2937,
                    Id: '30',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2938,
                    Id: '31',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2939,
                    Id: '32',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(401);
                        expect(resp.warnings[0].message).eql('This is warning!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2940,
                    Id: '33',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2941,
                    Id: '34',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005896',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2942,
                    Id: '35',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2943,
                    Id: '36',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.deletedRowsCount).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2944,
                    Id: '37',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2945,
                    Id: '38',
                    TestName: 'SCHEMA_POST_COUNT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2946,
                    Id: '39',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2947,
                    Id: '40',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2948,
                    Id: '41',
                    TestName: 'SCHEMA_GET_DISTINCT Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2949,
                    Id: '42',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 2950,
                    Id: '43',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2951,
                    Id: '44',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set warning in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1207']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2952,
                    Id: '45',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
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
                        expect(resp.warnings[0].code).eql(402);
                        expect(resp.warnings[0].message).eql('This is warning from posthook!');
                        expect(resp.data[0].first_name).eql('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 2953,
                    Id: '46',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'POSTGRESQL All Instance SCHEMA API pre/post hook Errors test',
                },
                {
                    No: 2954,
                    Id: '47',
                    TestName: 'SCHEMA_GET_ALL Set errors in pre and posthook in instance Schema API Get_all to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2955,
                    Id: '48',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers?limit=1',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2956,
                    Id: '49',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2957,
                    Id: '50',
                    TestName: 'SCHEMA_GET_ALL_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2958,
                    Id: '51',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/stream',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2959,
                    Id: '52',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2960,
                    Id: '53',
                    TestName: 'SCHEMA_GET_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2961,
                    Id: '54',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/get-by-id/2/customer_id',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2962,
                    Id: '55',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2963,
                    Id: '56',
                    TestName: 'SCHEMA_POST_BULK_INSERT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_BULK_INSERT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2964,
                    Id: '57',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005897',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2965,
                    Id: '58',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2966,
                    Id: '59',
                    TestName: 'SCHEMA_MASTER_SAVE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_MASTER_SAVE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2967,
                    Id: '60',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/master-save',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '200005898',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2968,
                    Id: '61',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2969,
                    Id: '62',
                    TestName: 'SCHEMA_UPDATE_MANY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_UPDATE_MANY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2970,
                    Id: '63',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-many',
                    Method: 'put',
                    Body: {
                        find: {
                            first_name: {
                                $in: [
                                    'GRACE',
                                    'MATTHEW',
                                ],
                            },
                        },
                        updateData: {
                            phone: 200005899,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2971,
                    Id: '64',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2972,
                    Id: '65',
                    TestName: 'SCHEMA_PUT_UPDATE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_PUT_UPDATE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2973,
                    Id: '66',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/update-by-id/MATTHEW/first_name',
                    Method: 'put',
                    Body: {
                        phone: 2000058910,
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2974,
                    Id: '67',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2975,
                    Id: '68',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '2000058911',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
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
                    PostHook: `this.temp['saved_data_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2976,
                    Id: '69',
                    TestName: 'SCHEMA_DEL_DELETE_BY_ID Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_DEL_DELETE_BY_ID";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2977,
                    Id: '70',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/',
                    Method: 'delete',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                        finalUrl = finalUrl + this.temp['saved_data_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved_data_id'];`,
                    // @formatter:on
                },
                {
                    No: 2978,
                    Id: '71',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2979,
                    Id: '72',
                    TestName: 'SCHEMA_POST_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2980,
                    Id: '73',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2981,
                    Id: '74',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2982,
                    Id: '75',
                    TestName: 'SCHEMA_POST_QUERY_STREAM Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_STREAM";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2983,
                    Id: '76',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query-stream',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2984,
                    Id: '77',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2985,
                    Id: '78',
                    TestName: 'Save new customer for below test case',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/save-single-or-multiple',
                    Method: 'post',
                    Body: {
                        first_name: 'Braden',
                        last_name: 'Lorenz',
                        phone: '2000058912',
                        last_update: '2022-05-16T12:46:17.357Z',
                        pincode: 93994,
                        shipping_id: 3,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$instance_name', ST.g.instances.postgresql.name);
                    `,
                    // @formatter:on
                },
                {
                    No: 2986,
                    Id: '79',
                    TestName: 'SCHEMA_POST_QUERY_DELETE Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_QUERY_DELETE";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2987,
                    Id: '80',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/query/delete',
                    Body: {
                        find: {
                            first_name: 'Braden',
                            last_name: 'Lorenz',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2988,
                    Id: '81',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2989,
                    Id: '82',
                    TestName: 'SCHEMA_POST_COUNT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_COUNT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2990,
                    Id: '83',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/count',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2991,
                    Id: '84',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2992,
                    Id: '85',
                    TestName: 'SCHEMA_GET_DISTINCT Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_GET_DISTINCT";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2993,
                    Id: '86',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Method: 'get',
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2994,
                    Id: '87',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
                {
                    No: 2995,
                    Id: '88',
                    TestName: 'SCHEMA_POST_DISTINCT_QUERY Set errors in pre and posthook in instance Schema API to check override posthook on prehook',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1213']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "SCHEMA_POST_DISTINCT_QUERY";
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                        body.databaseName = "inventory";
                        body.collectionName = "customers";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['get_all_instance_setting_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2996,
                    Id: '89',
                    TestName: 'Get above schema API response with warnings',
                    Url: '/schema/$admin_path/$instance_name/inventory/customers/distinct/first_name/',
                    Body: {
                        find: {
                            first_name: 'ED',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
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
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql('This is from Errors!');

                    `,
                    // @formatter:on
                },
                {
                    No: 2997,
                    Id: '90',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['get_all_instance_setting_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['get_all_instance_setting_id'];`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
