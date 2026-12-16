import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'GET BY ID',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
        col: 'customers',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 1,
                    Id: '1',
                    Docs: 'Y',
                    TestName: 'Simple Get By Id',
                    Params: '/get-by-id/1/',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 2,
                    Id: '2',
                    Docs: 'Y',
                    TestName: 'With select fields',
                    Params: '/get-by-id/1/',
                    QueryParams: {
                        select: 'first_name, last_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(Object.keys(resp.data).length).equals(3);
                        expect(resp.data).to.have.any.keys('first_name', 'last_name');
                    `,
                    // @formatter:on
                },
                {
                    No: 3,
                    Id: '3',
                    Docs: 'Y',
                    TestName: 'Primary key is string',
                    Collection: 'customers_strs',
                    Params: '/get-by-id/1/',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "mongodb") {
                            expect(resp.data._id).equals('1');
                        } else{
                        expect(resp.data.customer_id).equals('1');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 4,
                    Id: '4',
                    Docs: 'Y',
                    TestName: 'String primary key with select fields',
                    Collection: 'customers_strs',
                    Params: '/get-by-id/1/',
                    QueryParams: {
                        select: 'first_name, last_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(Object.keys(resp.data).length).equals(3);
                        expect(resp.data).to.have.any.keys('first_name', 'last_name');
                        if (tab.tabSettings.ins === "mongodb") {
                            expect(resp.data._id).equals('1');
                        } else{
                        expect(resp.data.customer_id).equals('1');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 5,
                    Id: '5',
                    Docs: 'NA',
                    TestName: 'The requested id not in the db',
                    Params: '/get-by-id/111/',
                    StatusCode: 200,
                    Success: true,
                    ErrorsCount: 0,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).equals(null);`,
                    // @formatter:on
                },
                {
                    No: 6,
                    Id: '6',
                    Docs: 'NA',
                    TestName: 'Send null as id',
                    Collection: 'customers_strs',
                    Params: '/get-by-id/null',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        expect(resp.data).equals(null);

                    `,
                    // @formatter:on
                },
                {
                    No: 7,
                    Id: '7',
                    Docs: 'NA',
                    TestName: 'Send undefined as id',
                    Params: '/get-by-id/undefined',
                    StatusCode: 400,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to convert 'undefined' to");`,
                    // @formatter:on
                },
                {
                    No: 8,
                    Id: '8',
                    Docs: 'NA',
                    TestName: 'Send id as string',
                    Params: '/get-by-id/\'1\'',
                    StatusCode: 400,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).contains("Unable to convert ''1'' to");
                    `,
                    // @formatter:on
                },
                {
                    No: 9,
                    Id: '9',
                    Docs: 'NA',
                    TestName: 'Send floating number as ID',
                    Params: '/get-by-id/1.1/',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if(!tab.tabSettings.ins === "postgresql") {
                            expect(resp.data).equals(null);
                        }

                    `,
                    // @formatter:on
                },
                {
                    No: 10,
                    Id: '10',
                    Docs: 'NA',
                    TestName: 'Add space before primary_key value',
                    Params: '/get-by-id/1/ customer_id',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 11,
                    Id: '11',
                    Docs: 'Y',
                    TestName: 'Use Deep with s_key, t_col, t_key, isMultiple, select, limit, sort, skip, find',
                    Params: '/get-by-id/1/',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                skip: 1,
                                t_key: 'owner_id',
                                isMultiple: true,
                                select: '-status',
                                limit: 5,
                                sort: 'name',
                                find: {
                                    category_id: {
                                        $in: [
                                            56572,
                                            89355,
                                        ],
                                    },
                                },
                            },
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            query.deep[0].t_col = "public.products"
                        }
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.customer_id[0].owner_id).equals(1);
                        expect(resp.data.customer_id[0].category_id).equals(56572);
                        expect(resp.data.customer_id[0]).to.not.have.any.keys('status');
                    `,
                    // @formatter:on
                },
                {
                    No: 12,
                    Id: '12',
                    Docs: 'NA',
                    TestName: 'Only Deep & Select working, all other are ignore',
                    Params: '/get-by-id/1/',
                    QueryParams: {
                        select: 'first_name',
                        skip: 1,
                        limit: 1,
                        sort: 'Asc',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 13,
                    Id: '13',
                    Docs: 'NA',
                    TestName: 'Requested id not found in db',
                    Params: '/get-by-id/999/',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).equals(null);`,
                    // @formatter:on
                },
                {
                    No: 14,
                    Id: '14',
                    Docs: 'NA',
                    TestName: 'limit not support in GET_BY_ID',
                    Params: '/get-by-id/100050/pincode',
                    QueryParams: {
                        limit: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.pincode).equals(100050);`,
                    // @formatter:on
                },
                {
                    TestName: '15 to 31 headers test cases',
                },
                {
                    No: 15,
                    Id: '15',
                    TestName: 'x-am-response-case: camelCase',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.any.key('customerId');`,
                    // @formatter:on
                },
                {
                    No: 16,
                    Id: '16',
                    TestName: 'x-am-response-case: capitalCase',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-response-case': 'capitalCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.any.key('Customer Id');`,
                    // @formatter:on
                },
                {
                    No: 17,
                    Id: '17',
                    TestName: 'x-am-response-case: pathCase',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-response-case': 'pathCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.any.key('customer/id');`,
                    // @formatter:on
                },
                {
                    No: 18,
                    Id: '18',
                    TestName: 'x-am-response-case: paramCase',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-response-case': 'paramCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.any.key('customer-id');`,
                    // @formatter:on
                },
                {
                    No: 19,
                    Id: '19',
                    TestName: 'x-am-response-object-type: make_flat',
                    Params: '/get-by-id/100050/pincode',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                    },
                    Headers: {
                        'x-am-response-object-type': 'make_flat',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.have.any.key('customer_id_name');
                        expect(resp.data).to.have.any.key('customer_id_description');
                    `,
                    // @formatter:on
                },
                {
                    No: 20,
                    Id: '20',
                    TestName: 'x-am-meta: true',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-meta': 'true',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.meta).to.have.any.key('executionTime');
                        expect(resp.meta).to.have.any.key('apiAccessGroups');
                    `,
                    // @formatter:on
                },
                {
                    No: 5640,
                    Id: '20B',
                    TestName: 'x-am-meta: true from outside the admin panel : the answer has no meta',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-meta': 'true',
                    },
                    OutsideThePanel: true,
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).to.not.have.any.key('meta');
                        expect(resp.data).to.not.be.null;
                    `,
                    // @formatter:on
                },
                {
                    No: 21,
                    Id: '20A',
                    TestName: 'x-am-meta: bhavesh',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-meta': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("For x-am-meta header, please provide 'true' to get meta info and 'false' to avoid meta info.");`,
                    // @formatter:on
                },
                {
                    No: 23,
                    Id: '22',
                    TestName: 'x-am-content-type-response: text/xml',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains('<?xml version');`,
                    // @formatter:on
                },
                {
                    No: 24,
                    Id: '23',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).contains('success: true');`,
                    // @formatter:on
                },
                {
                    No: 25,
                    Id: '24',
                    TestName: 'Set instance-api-settings for get-by-id customer table',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3029']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        for (let item of ST.g.testUserGeneratedInstances) {
                            if (item.name === tab.tabSettings.ins) body.instanceName = item.name;
                        }
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).true;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins-id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 26,
                    Id: '25',
                    TestName: 'Get by id and check x-am-data-source: api',
                    Params: '/get-by-id/100050/pincode',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 27,
                    Id: '26',
                    TestName: 'Get by id and check x-am-data-source: cache',
                    Params: '/get-by-id/100050/pincode',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    TestName: '26A, 26AB, 26AC, 26B, 26BA, 26BB ticket 393 test cases',
                },
                {
                    No: 28,
                    Id: '26A',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change query param order still we get cache in response',
                    Params: '/get-by-id/100050/pincode',
                    QueryParams: {
                        select: 'first_name',
                        skip: 1,
                        limit: 1,
                        sort: 'Asc',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 29,
                    Id: '26AB',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change query param order still we get cache in response',
                    Params: '/get-by-id/100050/pincode',
                    QueryParams: {
                        skip: 1,
                        limit: 1,
                        sort: 'Asc',
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 30,
                    Id: '26AC',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change query param order still we get cache in response',
                    Params: '/get-by-id/100050/pincode',
                    QueryParams: {
                        sort: 'Asc',
                        skip: 1,
                        limit: 1,
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 31,
                    Id: '26B',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of headers yet we get cache',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 32,
                    Id: '26BA',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of headers yet we get cache',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-response-case': 'camelCase',
                        'x-am-meta': 'true',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 33,
                    Id: '26BB',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of headers yet we get cache',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 34,
                    Id: '27',
                    TestName: 'Get by id check x-am-data-source: api, try with x-am-cache-control: reset_cache',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 35,
                    Id: '28',
                    TestName: 'Delete above saved instance-api-settings',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['ins-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['ins-id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['ins-id'];`,
                    // @formatter:on
                },
                {
                    No: 36,
                    Id: '29',
                    TestName: 'Get all secrets',
                    Url: '/sites/secrets/query',
                    Method: 'post',
                    Body: {
                        find: {
                            user: '',
                            active: true,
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
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if (item.name === 'S3 Service') this.temp['secret-id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 37,
                    Id: '30',
                    TestName: 'x-am-get-encrypted-data\':\'get_only_encryption\'',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(null);
                        expect(resp.encryptedData.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 38,
                    Id: '31',
                    TestName: 'x-am-get-encrypted-data\':\'get_data_and_encryption\'',
                    Params: '/get-by-id/100050/pincode',
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.pincode).eql(100050);
                        expect(resp.encryptedData.length).gte(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['secret-id'];`,
                    // @formatter:on
                },
                {
                    No: 39,
                    Id: '32',
                    Docs: 'Y',
                    TestName: 'We have multiple matching but we always get only one in response',
                    Params: '/get-by-id/100050/pincode',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.pincode).eql(100050);`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'get',
                ins: 'mongodb',
            },
            tests: [
                {
                    No: 40,
                    Id: '1',
                    TestName: 'Simple Get By Id',
                    Params: '/get-by-id/60ae24c8c37cd955cc144162',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).equals('60ae24c8c37cd955cc144162');`,
                    // @formatter:on
                },
                {
                    No: 41,
                    Id: '2',
                    TestName: 'With select fields',
                    Params: '/get-by-id/60ae24c8c37cd955cc144162',
                    QueryParams: {
                        select: 'first_name, last_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data._id).equals('60ae24c8c37cd955cc144162');
                        expect(typeof resp.data.phone === 'undefined').equals(true);
                        expect(Object.keys(resp.data).length).equals(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 42,
                    Id: '3',
                    TestName: 'Non object id primary key',
                    Collection: 'customers_strs',
                    Params: '/get-by-id/1',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).equals('1');`,
                    // @formatter:on
                },
                {
                    No: 43,
                    Id: '4',
                    TestName: 'String primary key with select fields',
                    Collection: 'customers_strs',
                    Params: '/get-by-id/1',
                    QueryParams: {
                        select: 'first_name, last_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data._id).equals('1');
                        expect(typeof resp.data.phone === 'undefined').equals(true);
                        expect(Object.keys(resp.data).length).equals(3);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'get',
                ins: '*',
            },
            tests: [
                {
                    No: 44,
                    Id: '1',
                    TestName: 'Get without token and get error',
                    StatusCode: 401,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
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
                    No: 45,
                    Id: '2',
                    TestName: 'Get with null token and get error',
                    StatusCode: 401,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token = null;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 46,
                    Id: '3',
                    TestName: 'Add select value as number',
                    QueryParamsStr: '{select:22}',
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                },
                {
                    No: 47,
                    Id: '4',
                    TestName: 'Set undefined as select & deep',
                    QueryParams: {
                        select: 'undefined',
                        deep: 'undefined',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [undefined] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 48,
                    Id: '5',
                    TestName: 'deep=null',
                    Params: '/get-by-id/3/',
                    QueryParams: {
                        deep: 'null',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "mongodb") {
                            expect(resp.data._id).equals("60ae247ac37cd955cc144160");
                        } else {
                            expect(resp.data.customer_id).equals(3);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 49,
                    Id: '6',
                    TestName: 'User which does not have access',
                    Params: '/get-by-id/1/',
                    StatusCode: 401,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp.token = testGlobals.token;
                        testGlobals.token= "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJfaWQiOiI1ZjhkZGQyM2Y3MzU0NDQ5M2NjNWVlOTgiLCJ0aW1lIjoiMjAyMS0wNi0yNVQwNDoyODowMS4xOTFaIiwiaXNQcnZUa25SZXEiOnRydWUsImlhdCI6MTYyNDU5NTI4MX0.KedOwlSJ3k2Zmu2uzx3-Dpp78Jxr4fR46Iv6RYiPL4I";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Authorization header 'x-am-authorization' is not valid.");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 50,
                    Id: '7',
                    TestName: 'Select Value set \'FIRST_NAME\' CAPITAL',
                    Params: '/get-by-id/1/',
                    QueryParams: {
                        select: 'FIRST_NAME',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [FIRST_NAME] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 51,
                    Id: '8',
                    TestName: 'Send null as id',
                    Params: '/get-by-id/null',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        expect(resp.data).eql(undefined);

                    `,
                    // @formatter:on
                },
                {
                    No: 52,
                    Id: '9',
                    TestName: 'Give id as alphanumeric char',
                    Params: '/get-by-id/data',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).contain("Unable to convert");
                    `,
                    // @formatter:on
                },
                {
                    No: 53,
                    Id: '10',
                    TestName: 'Set primary_key as unknown key',
                    Params: '/get-by-id/4/owner_dd',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).contain("not found in schema.");
                    `,
                    // @formatter:on
                },
                {
                    No: 54,
                    Id: '11',
                    TestName: 'Do not provide id param value',
                    Params: '/get-by-id/',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).contain("Please provide id param value");
                    `,
                    // @formatter:on
                },
                {
                    No: 55,
                    Id: '13',
                    TestName: 'Set primary_key as wrong type',
                    Params: '/get-by-id/asdf/pincode',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).contain("Unable to convert");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'For ticket 122',
                },
                {
                    No: 56,
                    Id: '14',
                    TestName: 'Only id & primaryKey param is accept',
                    Params: '/get-by-id/100050/pincode/customer_id',
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('API not found.');`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
