import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'USERS AND PERMISSION',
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
                    No: 1785,
                    Id: '1',
                    TestName: 'Create AM Dev Account',
                    Url: '/sites/users',
                    Body: {
                        name: 'Developer_One',
                        email: 'devonetwo3@example.com',
                        password: 'U2FsdGVkX1/46lfg4o2J3QdqJGXFlKflHVfUGnVTTNc=',
                        user: '',
                        userType: 'DEVELOPER',
                        apiPath: 'devone',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("Developer_One");
                        expect(resp.data.email).eql("devonetwo3@example.com");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['devloperOneId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1786,
                    Id: '2',
                    TestName: 'Get AM Dev Account',
                    Url: '/sites/users/$admin_path',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['devloperOneId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("Developer_One");
                        expect(resp.data.email).eql("devonetwo3@example.com");
                    `,
                    // @formatter:on
                },
                {
                    No: 1787,
                    Id: '3',
                    TestName: 'Update AM Dev Account',
                    Url: '/sites/users/$admin_path?select=_id',
                    Method: 'PUT',
                    Body: {
                        name: 'Developer_One',
                        email: 'devonetwo3@example.com',
                        password: 'U2FsdGVkX1/46lfg4o2J3QdqJGXFlKflHVfUGnVTTNc=',
                        user: '',
                        userType: 'DEVELOPER',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['devloperOneId']);
                        body.user =  ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['devloperOneId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1788,
                    Id: '4',
                    TestName: 'Login By Above AM Account',
                    Url: '/sites/users/login',
                    Body: {
                        email: 'devonetwo3@example.com',
                        password: 'U2FsdGVkX1/46lfg4o2J3QdqJGXFlKflHVfUGnVTTNc=',
                        captcha: 'abcd_6666666666',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("Developer_One");
                        expect(resp.data.email).eql("devonetwo3@example.com");
                    `,
                    // @formatter:on
                },
                {
                    No: 1789,
                    Id: '5',
                    TestName: 'Delete AM Dev Account',
                    Url: '/sites/users/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['devloperOneId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['devloperOneId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['devloperOneId'];`,
                    // @formatter:on
                },
                {
                    TestName: '6,7,8,9 for ticket 258',
                },
                {
                    No: 1790,
                    Id: '6',
                    TestName: 'Add API User',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'Prakash Patel',
                        username: 'pako',
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('Prakash Patel');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api_user_id_6'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1791,
                    Id: '7',
                    TestName: 'Get all Groups list',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groups_list'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1792,
                    Id: '8',
                    TestName: 'Give some groups permission to above user',
                    Url: '/sites/api-users/$user_id?select=_id',
                    Method: 'PUT',
                    Body: {
                        _id: '',
                        name: 'Prakash Patel',
                        username: 'pako',
                        groupNames: [],
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$user_id',this.temp['api_user_id_6']);
                        body._id = this.temp['api_user_id_6'];
                        body.user = ST.g.adminUser._id;
                        body.groupNames.push(this.temp['groups_list'][0].name);
                        body.groupNames.push(this.temp['groups_list'][2].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['api_user_id_6']);`,
                    // @formatter:on
                },
                {
                    No: 1793,
                    Id: '9',
                    TestName: 'Get above user details and check groups list',
                    Url: '/sites/api-users/$user_id',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$user_id',this.temp['api_user_id_6']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.groupNames[0]).eql(this.temp['groups_list'][0].name);
                        expect(resp.data.groupNames[1]).eql(this.temp['groups_list'][2].name);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '10 to 22 for ticket 211',
                },
                {
                    No: 1794,
                    Id: '10',
                    TestName: 'Save new Group',
                    Url: '/sites/groups',
                    Body: {
                        name: 'group_permission',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('group_permission');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['group_permission_id'] = resp.data._id;this.temp['group_permission_name'] = resp.data.name;`,
                    // @formatter:on
                },
                {
                    No: 1795,
                    Id: '12',
                    TestName: 'Get all Instance list',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                            label: 1,
                            active: 1,
                            type: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['instance_list'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1796,
                    Id: '13',
                    TestName: 'Get all Custom APIs',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                            label: 1,
                            path: 1,
                            active: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom_api_list'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1797,
                    Id: '14',
                    TestName: 'Get System APIs list',
                    Url: '/sites/instances/$admin_path/system-api-list',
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
                    PostHook: `this.temp['system_api_list'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1798,
                    Id: '15',
                    TestName: 'Save Instance>Database>Collection in above saved group, and test it was added or not',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3017']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('saveGroupWithInstanceDatabaseCollectionSupportedApisSchemaFields');`,
                    // @formatter:on
                },
                {
                    No: 1799,
                    Id: '16',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/saveGroupWithInstanceDatabaseCollectionSupportedApisSchemaFields',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = {
                            "group_permission_id": this.temp['group_permission_id'],
                            "instance_list" : this.temp['instance_list'],
                            "custom_api_list" : this.temp['custom_api_list'],
                            "system_api_list" : this.temp['system_api_list'],
                            "user":ST.g.adminUser._id.toString()
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.updateGroup._id).eql(this.temp['group_permission_id']);
                        expect(resp.data.gotFirstInstances).true;
                        expect(resp.data.gotSecondInstances).true;
                        expect(resp.data.gotFirstDatabase).true;
                        expect(resp.data.gotSecondDatabase).true;
                        expect(resp.data.gotFirstCollection).true;
                        expect(resp.data.gotSecondCollection).true;
                        expect(resp.data.gotSupportedApis).true;
                        expect(resp.data.gotFields).true;
                    `,
                    // @formatter:on
                },
                {
                    No: 1800,
                    Id: '17',
                    TestName: 'Save Custom APIs in the above added group, and test it was added or not',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('saveGroupWithCustomApis');`,
                    // @formatter:on
                },
                {
                    No: 1801,
                    Id: '18',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/saveGroupWithCustomApis',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = {
                            "group_permission_id": this.temp['group_permission_id'],
                            "custom_api_list" : this.temp['custom_api_list'],
                            "user":ST.g.adminUser._id.toString()
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.updateGroup.data._id).eql(this.temp['group_permission_id']);
                        expect(resp.data.gotCustomApis).true;
                    `,
                    // @formatter:on
                },
                {
                    No: 1802,
                    Id: '19',
                    TestName: 'Save System APIs in the above added group, and test it was added or not',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('saveGroupWithSystemApis');`,
                    // @formatter:on
                },
                {
                    No: 1803,
                    Id: '20',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/saveGroupWithSystemApis',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body = {
                            "group_permission_id": this.temp['group_permission_id'],
                            "system_api_list" : this.temp['system_api_list'],
                            "user":ST.g.adminUser._id.toString()
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.updateGroup.data._id).eql(this.temp['group_permission_id']);
                        expect(resp.data.gotSystemApis).true;
                    `,
                    // @formatter:on
                },
                {
                    TestName: '23 - 35 for ticket 389',
                },
                {
                    No: 1804,
                    Id: '23',
                    TestName: 'Get all Groups list',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groups_list_new'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1805,
                    Id: '24',
                    TestName: 'Give some groups permission to user \'pako\'',
                    Url: '/sites/api-users/$user_id?select=_id',
                    Method: 'PUT',
                    Body: {
                        _id: '',
                        name: 'Prakash Patel',
                        username: 'pako',
                        groupNames: [],
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$user_id',this.temp['api_user_id_6']);
                        body._id = this.temp['api_user_id_6'];
                        body.user = ST.g.adminUser._id;
                        for (let item of this.temp['groups_list_new']) {
                            if (item.name === 'group_permission') {body.groupNames.push(item.name);}
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1806,
                    Id: '25A',
                    TestName: 'In any above test cases the PAKO user pass is changed so now we name its key of the secret again',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: {
                        name: 'Prakash Patel',
                        username: 'pako',
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['api_user_id_6']);
                        body.user =  ST.g.adminUser._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 1807,
                    Id: '25',
                    TestName: 'Get token for user \'pako\'',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'pako',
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
                    PostHook: `this.temp['pako-token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 1808,
                    Id: '26',
                    TestName: 'Not access of customer collection, Mongo> inventory > customers > Get_All, we got an error',
                    Method: 'get',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("User 'Prakash Patel' with username 'pako' is not having access to this API '/api/schema/test/mongodb/inventory/customers'.");`,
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
                    No: 1809,
                    Id: '27',
                    TestName: 'Not access of field, Mysql_8 > inventory > customers > Get_All, we did not got customer_id in the response',
                    Url: '/schema/$test/mysql_8/inventory/customers',
                    Method: 'get',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                        finalUrl = finalUrl.replace('$test', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item).to.not.have.property('customer_id');
                        }
                    `,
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
                    No: 1810,
                    Id: '28',
                    TestName: 'Not access of getById API, Mysql_8 > inventory > customers > Get_By_Id, we did not got access of getById',
                    Method: 'get',
                    Params: '/get-by-id/1/',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("User 'Prakash Patel' with username 'pako' is not having access to this API '/api/schema/test/mongodb/inventory/customers/get-by-id/1/'.");`,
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
                    No: 1811,
                    Id: '29',
                    TestName: 'Not access of database, Mongodb > addin_db > aipl_contacts > Get_All',
                    Url: '/gen/$test/mongodb/addin_db/aipl_contacts',
                    Method: 'get',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                        finalUrl = finalUrl.replace('$test', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("User 'Prakash Patel' with username 'pako' is not having access to this API '/api/gen/test/mongodb/addin_db/aipl_contacts'.");`,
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
                    No: 1812,
                    Id: '30',
                    TestName: 'Not access of Instance, Mariadb > inventory > customers > Get_All',
                    Url: '/schema/$test/mariadb/inventory/customers',
                    Method: 'get',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                        finalUrl = finalUrl.replace('$test', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("User 'Prakash Patel' with username 'pako' is not having access to this API '/api/schema/test/mariadb/inventory/customers'.");`,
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
                    No: 1813,
                    Id: '31',
                    TestName: 'Not access of System API, get-table-meta',
                    Url: '/system-api/$test/get-table-meta',
                    Body: {
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers',
                    },
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `this.temp.token = testGlobals.token; testGlobals.token = ''; test.Headers['x-am-authorization'] = this.temp['pako-token']; finalUrl = finalUrl.replace('$test', ST.g.adminUser.apiPath); test.Headers['authorization'] = '';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("You are not authorized to access this API.");`,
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
                    No: 1814,
                    Id: '32',
                    TestName: 'Save new custom API which is not accessible by the \'pako\' user',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('notAccessibleByUser');`,
                    // @formatter:on
                },
                {
                    No: 1815,
                    Id: '33',
                    TestName: 'Use above API',
                    Url: '/custom-api/$test/notAccessibleByUser',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['pako-token'];
                        finalUrl = finalUrl.replace('$test', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("User 'Prakash Patel' with username 'pako' is not having access to this API '/api/custom-api/test/notAccessibleByUser'.");`,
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
                    TestName: '36 to 39 for ticket 406',
                },
                {
                    No: 1816,
                    Id: '36',
                    TestName: 'Save new custom API which is not accessible by the \'pako\' user If user have Custom APIs permission that means that user have all APIs permission in that custom APIs',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('userDoesNotHaveCollectionPermission');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['c-36-id'] = resp.data.name;`,
                    // @formatter:on
                },
                {
                    No: 1817,
                    Id: '37',
                    TestName: 'Get group "group_permission" data',
                    Url: '/sites/groups/$group_id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$group_id', this.temp['group_permission_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['group_permission'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1818,
                    Id: '38',
                    TestName: 'Add above custom API permission to user \'pako\'',
                    Url: '/sites/groups/$group_id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['group_permission'];
                        body.queryParams.customApiNames.push(this.temp['c-36-id'].toString());
                        finalUrl = finalUrl.replace('$group_id', this.temp['group_permission_id']);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '40 to 44 for ticket 435',
                },
                {
                    No: 1819,
                    Id: '40',
                    TestName: 'Create Admin user',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4024']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.email).eql("tata@example.com");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin_tata'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1820,
                    Id: '41',
                    TestName: 'Try to create user with same email id',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4024']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("This email is already used in the system.");`,
                    // @formatter:on
                },
                {
                    No: 1821,
                    Id: '42',
                    TestName: 'Try to create user with same API PATH',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4024']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.email = "tata1@example.com"`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("This api path is already used in the system.");`,
                    // @formatter:on
                },
                {
                    No: 1822,
                    Id: '43',
                    TestName: 'Try to create user without userType',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4024']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `delete body.userType;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide userType.");`,
                    // @formatter:on
                },
                {
                    No: 1823,
                    Id: '44',
                    TestName: 'Delete the admin user above added',
                    Url: '/sites/users/$admin_tata',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl= finalUrl.replace('$admin_tata',this.temp['admin_tata']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['admin_tata']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['admin_tata'];`,
                    // @formatter:on
                },
                {
                    TestName: '45 to 48 for ticket 439',
                },
                {
                    No: 1824,
                    Id: '45',
                    TestName: 'Get all Groups list',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {
                            name: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user =  ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groups_list_new'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1825,
                    Id: '46',
                    TestName: 'Get \'Default\' group',
                    Url: '/sites/groups/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        for (let item of this.temp['groups_list_new']) {
                            if (item.name === 'group_permission') this.temp['groupPermission_group_id'] = item._id;
                        }
                        finalUrl = finalUrl.replace('$admin_path', this.temp['groupPermission_group_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groupPermission'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1826,
                    Id: '47',
                    TestName: 'Update name of group \'group_permission\'',
                    Url: '/sites/groups/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['groupPermission'];
                        body.name = 'my_group_permission';
                        finalUrl = finalUrl.replace('$admin_path', this.temp['groupPermission_group_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("my_group_permission");
                        expect(resp.data.queryParams).eql(this.temp['groupPermission'].queryParams);
                        expect(resp.data.queryParamsMap).eql(this.temp['groupPermission'].queryParamsMap);
                    `,
                    // @formatter:on
                },
                {
                    No: 1827,
                    Id: '48',
                    TestName: 'Again Update name of group \'my_group_permission\' to \'group_permission\'',
                    Url: '/sites/groups/$admin_path',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['groupPermission'];
                        body.name = 'group_permission';
                        finalUrl = finalUrl.replace('$admin_path', this.temp['groupPermission_group_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("group_permission");
                        expect(resp.data.queryParams).eql(this.temp['groupPermission'].queryParams);
                        expect(resp.data.queryParamsMap).eql(this.temp['groupPermission'].queryParamsMap);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['groupPermission'];
                        delete this.temp['groupPermission_group_id'];
                        delete this.temp['groups_list_new'];
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 441',
                },
                {
                    No: 1828,
                    Id: '49',
                    TestName: 'Create ADMIN Account',
                    Url: '/sites/users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        console.log(finalUrl);
                        console.log(resp);
                        expect(resp.data.name).eql("admin89");
                        expect(resp.data.email).eql("admin89@example.com");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['admin89_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1829,
                    Id: '50',
                    TestName: 'Login By Above AM Account',
                    Url: '/sites/users/login',
                    Body: {
                        email: 'admin89@example.com',
                        password: 'U2FsdGVkX1/46lfg4o2J3QdqJGXFlKflHVfUGnVTTNc=',
                        captcha: 'abcd_6666666666',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("admin89");
                        expect(resp.data.email).eql("admin89@example.com");
                    `,
                    // @formatter:on
                },
                {
                    No: 1830,
                    Id: '51',
                    TestName: 'Delete ADMIN Account',
                    Url: '/sites/users/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['admin89_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['admin89_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['admin89_id'];`,
                    // @formatter:on
                },
                {
                    TestName: '52,53,54 for ticket 487 When doing pull operation on Array operation API, the unaccess field should not be come in PULL response. Group setup already done in 15,16 test above',
                },
                {
                    No: 1831,
                    Id: '52',
                    TestName: 'Give some groups permission to PAKO user',
                    Url: '/sites/api-users/$user_id?select=_id',
                    Method: 'PUT',
                    Body: {
                        _id: '',
                        name: 'Prakash Patel',
                        username: 'pako',
                        groupNames: [],
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$user_id',this.temp['api_user_id_6']);
                        body._id = this.temp['api_user_id_6'];
                        body.user = ST.g.adminUser._id;
                        body.groupNames.push(this.temp['group_permission_name']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['api_user_id_6']);`,
                    // @formatter:on
                },
                {
                    No: 1832,
                    Id: '53',
                    TestName: 'PULL array operation, found by \'customer_id\' : a column which may be read, although it may not be written',
                    Collection: 'array_operation_tests',
                    Method: 'put',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5024']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['pako-token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].length).greaterThan(0);
                        for (const row of resp.data[0]) {
                            expect(row.ages.length).greaterThan(0);
                            for (const item of row.ages) expect(item).to.not.have.any.keys('country_id');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6654,
                    Id: '53A',
                    TestName: 'The items of a list can not be asked for by a column the group hides',
                    Collection: 'array_operation_tests',
                    Method: 'put',
                    Params: '/array-operations',
                    Body: {
                        find: { 'ages.country_id': 1 },
                        operations: [{ operation: 'pull', path: 'ages', queryToRemove: { age: 9800 } }],
                    },
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['pako-token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(403);
                        expect(resp.errors[0].type).eql('columnNotReadable');
                        expect(JSON.stringify(resp), 'the name of a hidden column is not told').not.contain('country_id');
                    `,
                    // @formatter:on
                },
                {
                    No: 6655,
                    Id: '53B',
                    TestName: 'Nor can they be taken out by one',
                    Collection: 'array_operation_tests',
                    Method: 'put',
                    Params: '/array-operations',
                    Body: {
                        find: { customer_id: 4 },
                        operations: [{ operation: 'pull', path: 'ages', queryToRemove: { country_id: 1 } }],
                    },
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['pako-token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(403);
                        expect(resp.errors[0].type).eql('columnNotReadable');
                        expect(JSON.stringify(resp), 'the name of a hidden column is not told').not.contain('country_id');
                    `,
                    // @formatter:on
                },
                {
                    No: 6656,
                    Id: '53C',
                    TestName: 'A column which may be read only is not written',
                    Collection: 'array_operation_tests',
                    Method: 'put',
                    Params: '/array-operations',
                    Body: {
                        find: { customer_id: 4 },
                        operations: [{ operation: 'set', path: 'ages', dataToSet: { customer_id: 5 }, arrayFilters: [{ 'item.age': 9800 }] }],
                    },
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['pako-token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).eql(403);
                        expect(resp.errors[0].field).eql('customer_id');
                        expect(resp.errors[0].message).eql('Your groups do not let you write "customer_id".');
                    `,
                    // @formatter:on
                },
                {
                    No: 1833,
                    Id: '54',
                    TestName: 'PULL array operation, and check the \'country_id\' should not come in response',
                    Collection: 'array_operation_tests',
                    Method: 'put',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5025']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `testGlobals.token = this.temp['pako-token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data[0][0].ages) {
                            expect(item).to.not.have.any.keys("country_id");
                            expect(item.age).to.not.eql(98);
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['pako-token'];
                        delete this.temp['group_permission_id'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6506,
                    Id: 'AU1',
                    TestName: 'An API user can not be made with a typed password : its password lives in the default secret',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'Typed password',
                        username: 'typed_password',
                        password: '12345',
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('can not be sent');`,
                    // @formatter:on
                },
                {
                    No: 6507,
                    Id: 'AU2',
                    TestName: 'An API user can not be made without the path of its password',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'No path',
                        username: 'no_password_path',
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Please select the password path');`,
                    // @formatter:on
                },
                {
                    No: 6508,
                    Id: 'AU3',
                    TestName: 'Many API users at once follow the same rule',
                    Url: '/sites/api-users',
                    Body: [
                        {
                            name: 'One of many',
                            username: 'one_of_many',
                            apiUserPasswordPath: 'common.apiUserPasswords.default',
                            user: '',
                        },
                        {
                            name: 'Two of many',
                            username: 'two_of_many',
                            password: '12345',
                            apiUserPasswordPath: 'common.apiUserPasswords.default',
                            user: '',
                        },
                    ],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `for (const item of body) item.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('can not be sent');`,
                    // @formatter:on
                },
                {
                    No: 6509,
                    Id: 'AU4',
                    TestName: 'An API user with the path of its password : the path is on, no password is kept',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'By path',
                        username: 'by_password_path',
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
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
                    Validate: `expect(resp.data.apiUserPasswordPath).eql('common.apiUserPasswords.default'); expect(resp.data.enablePasswordPath).eql(true); expect(resp.data.password).to.not.be.ok;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api_user_by_path'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6510,
                    Id: 'AU5',
                    TestName: 'A typed password can not come later either',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: {
                        password: '12345',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('can not be sent');`,
                    // @formatter:on
                },
                {
                    No: 6511,
                    Id: 'AU6',
                    TestName: 'Its path can not be emptied',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: {
                        apiUserPasswordPath: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Please select the password path');`,
                    // @formatter:on
                },
                {
                    No: 6512,
                    Id: 'AU7',
                    TestName: 'A whole document which names no path is refused',
                    Url: '/sites/api-users/$id/replace',
                    Method: 'PUT',
                    Body: {
                        name: 'By path',
                        username: 'by_password_path',
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']); body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Please select the password path');`,
                    // @formatter:on
                },
                {
                    No: 6513,
                    Id: 'AU8',
                    TestName: 'Other fields change without naming the path',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: {
                        name: 'By path renamed',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                },
                {
                    No: 6514,
                    Id: 'AU9',
                    TestName: 'The path changes',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: {
                        apiUserPasswordPath: 'common.apiUserPasswords.other',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                },
                {
                    No: 6515,
                    Id: 'AU10',
                    TestName: 'The API user has the new path and the new name, and still no password',
                    Url: '/sites/api-users/$id',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('By path renamed'); expect(resp.data.apiUserPasswordPath).eql('common.apiUserPasswords.other'); expect(resp.data.enablePasswordPath).eql(true); expect(resp.data.password).to.not.be.ok;`,
                    // @formatter:on
                },
                {
                    No: 6555,
                    Id: 'AU10A',
                    TestName: 'A key the secret does not have : no token, and the answer says which key',
                    Url: '/system-api/$admin_path/token',
                    Body: { u: 'by_password_path', p: '12345' },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('Please provide password in path [common.apiUserPasswords.other] in default secret.');`,
                    // @formatter:on
                },
                {
                    No: 6556,
                    Id: 'AU10B',
                    TestName: 'The key of a password the secret has',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: { apiUserPasswordPath: 'common.apiUserPasswords.default' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                },
                {
                    No: 6557,
                    Id: 'AU10C',
                    TestName: 'A wrong password : no token',
                    Url: '/system-api/$admin_path/token',
                    Body: { u: 'by_password_path', p: 'not the password' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.null;`,
                    // @formatter:on
                },
                {
                    No: 6558,
                    Id: 'AU10D',
                    TestName: 'What the key holds : a token, and a refresh token',
                    Url: '/system-api/$admin_path/token',
                    Body: { u: 'by_password_path', p: '12345' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token).to.be.a('string'); expect(resp.data.refresh_token).to.be.a('string');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['by_path_token'] = resp.data.token; this.temp['by_path_refresh'] = resp.data.refresh_token;`,
                    // @formatter:on
                },
                {
                    No: 6559,
                    Id: 'AU10E',
                    TestName: 'Its token is known : this API user is in no group, so an API of the account refuses what it may not read',
                    Url: '/schema/test/mongodb/inventory/customers',
                    Method: 'get',
                    Headers: { 'x-am-authorization': '' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `this.temp.token = testGlobals.token; testGlobals.token = ''; test.Headers['x-am-authorization'] = this.temp['by_path_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('is not having access to this API');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token; delete this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 6560,
                    Id: 'AU10F',
                    TestName: 'Another field changes : its token stays',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: { name: 'By path renamed again' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                },
                {
                    No: 6561,
                    Id: 'AU10G',
                    TestName: 'The token after that change is still known',
                    Url: '/schema/test/mongodb/inventory/customers',
                    Method: 'get',
                    Headers: { 'x-am-authorization': '' },
                    StatusCode: 403,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `this.temp.token = testGlobals.token; testGlobals.token = ''; test.Headers['x-am-authorization'] = this.temp['by_path_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains('is not having access to this API');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token; delete this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 6562,
                    Id: 'AU10H',
                    TestName: 'The key changes : the password changed, every token made before ends',
                    Url: '/sites/api-users/$id',
                    Method: 'PUT',
                    Body: { apiUserPasswordPath: 'common.apiUserPasswords.other' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                },
                {
                    No: 6563,
                    Id: 'AU10I',
                    TestName: 'The token made before the key changed is refused',
                    Url: '/schema/test/mongodb/inventory/customers',
                    Method: 'get',
                    Headers: { 'x-am-authorization': '' },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `this.temp.token = testGlobals.token; testGlobals.token = ''; test.Headers['x-am-authorization'] = this.temp['by_path_token'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token; delete this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 6564,
                    Id: 'AU10J',
                    TestName: 'Its refresh token gives no new token either',
                    Url: '/system-api/$admin_path/token',
                    Body: { refresh_token: '' },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath); body.refresh_token = this.temp['by_path_refresh'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.be.null;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['by_path_token']; delete this.temp['by_path_refresh'];`,
                    // @formatter:on
                },
                {
                    No: 6516,
                    Id: 'AU11',
                    TestName: 'Remove that API user',
                    Url: '/sites/api-users/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['api_user_by_path']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['api_user_by_path'];`,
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
