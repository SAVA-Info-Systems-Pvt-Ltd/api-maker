import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'GET ALL',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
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
                    No: 57,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simply Get All',
                    StatusCode: 200,
                    DataCount: 0,
                },
                {
                    No: 58,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Simple Get By Id',
                    QueryParams: {
                        customer_id: 1,
                    },
                    StatusCode: 200,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 59,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Get with query parameter and get multiple data',
                    QueryParams: {
                        first_name: 'PENELOPE',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 60,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'SAVE Data Sample',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'MAYUR',
                        last_name: 'PATEL',
                        phone: 1123456788,
                        pincode: 159878,
                        shipping_id: 2,
                        last_update: '2006-02-15T04:34:33.827Z',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).equals(11);`,
                    // @formatter:on
                },
                {
                    No: 61,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Get Saved Row',
                    QueryParams: {
                        customer_id: 11,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.customer_id).equals(11);`,
                    // @formatter:on
                },
                {
                    No: 62,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'Delete Save Row',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            customer_id: 11,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 63,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Get Saved Row Again',
                    QueryParams: {
                        customer_id: 11,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 0,
                },
                {
                    No: 64,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Bulk Insert multiple records',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            first_name: 'JAMES',
                            last_name: 'BOND',
                            phone: 9123454789,
                            pincode: 989898,
                            shipping_id: 2,
                            last_update: '2006-02-15T04:34:00.000Z',
                        },
                        {
                            first_name: 'JAMES2',
                            last_name: 'BOND2',
                            phone: 9323456789,
                            pincode: 787878,
                            shipping_id: 2,
                            last_update: '2006-02-14T04:35:00.000Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    DataCount: 2,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).equals(12);
                        expect(resp.data[1].customer_id).equals(13);
                        expect(resp.data[0].first_name).equals('JAMES');
                        expect(resp.data[1].first_name).equals('JAMES2');
                        expect(resp.data[0].last_update.indexOf('2006-02-15')).gte(0);
                        expect(resp.data[1].last_update.indexOf('2006-02-14')).gte(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 65,
                    Id: '9',
                    Doc: 'Y',
                    TestName: 'Add limit query parameter and get limited data',
                    QueryParams: {
                        limit: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 2,
                },
                {
                    No: 66,
                    Id: '10',
                    Doc: 'Y',
                    TestName: 'Add single sort query parameter and get only selected columns data',
                    QueryParams: {
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item).to.have.property('first_name');`,
                    // @formatter:on
                },
                {
                    No: 67,
                    Id: '11',
                    Doc: 'Y',
                    TestName: 'Add multiple sort query parameter and get only selected columns data',
                    QueryParams: {
                        select: 'first_name, last_name, phone',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `
                        expect(item).to.have.property('first_name');
                        expect(item).to.have.property('last_name');
                        expect(item).to.have.property('phone');
                    `,
                    // @formatter:on
                },
                {
                    No: 68,
                    Id: '12',
                    Doc: 'Y',
                    TestName: 'find query parameter and get data',
                    QueryParams: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 69,
                    Id: '13',
                    Doc: 'NA',
                    TestName: 'Give wrong query parameter name and get error (BUG)',
                    QueryParams: {
                        find: {
                            first_namee: 'PENELOPE',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.httpStatus).equals(400);
                        expect(resp.errors[0].field).equals('first_namee');
                        expect(resp.errors[0].message).contains('Unable to find property');
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'API QUERY PARAM library test cases',
                },
                {
                    No: 70,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$eq, key=val, type=public',
                    QueryParamsStr: 'customer_id=3',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).equals(3);`,
                    // @formatter:on
                },
                {
                    No: 71,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$gt, key>val, count>5',
                    QueryParamsStr: 'customer_id>3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                expect(resp.data[0].customer_id).equals(4);
                                resp.data.forEach((res)=>{
                                    expect(res.customer_id).not.equal(1);
                                    expect(res.customer_id).not.equal(2);
                                    expect(res.customer_id).not.equal(3);
                                })
                            `,
                    // @formatter:on
                },
                {
                    No: 72,
                    Id: '16',
                    Doc: 'Y',
                    TestName: '$gte, key>=val, rating>=9.5',
                    QueryParamsStr: 'customer_id>=3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                expect(resp.data[0].customer_id).equals(3);
                                resp.data.forEach((res)=>{
                                    expect(res.customer_id).not.equal(1);
                                    expect(res.customer_id).not.equal(2);
                                })
                            `,
                    // @formatter:on
                },
                {
                    No: 73,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$lt, key>val, createdAt<2016-01-01',
                    QueryParamsStr: 'customer_id>3&phone<5123456789',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                expect(resp.data[0].customer_id).equals(4);
                                expect(resp.data[1].customer_id).equals(5);
                            `,
                    // @formatter:on
                },
                {
                    No: 74,
                    Id: '18',
                    Doc: 'Y',
                    TestName: '$lte, key<=val, score<=-5',
                    QueryParamsStr: 'customer_id>3&phone<=5123456789',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 3,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                expect(resp.data[0].customer_id).equals(4);
                                expect(resp.data[1].customer_id).equals(5);
                                expect(resp.data[2].customer_id).equals(6);
                            `,
                    // @formatter:on
                },
                {
                    No: 75,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$ne, key!=val, status!=success',
                    QueryParamsStr: 'first_name!=JENNIFER',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                resp.data.forEach((res)=>{
                                    expect(res.customer_id).not.equals(4);
                                })
                            `,
                    // @formatter:on
                },
                {
                    No: 76,
                    Id: '20',
                    Doc: 'Y',
                    TestName: '$nin, key!=val1,val2, lang!=fr,en',
                    QueryParamsStr: 'first_name!=JENNIFER,PENELOPE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                resp.data.forEach((res)=>{
                                    expect(res.customer_id).not.equals(1);
                                    expect(res.customer_id).not.equals(4);
                                })
                            `,
                    // @formatter:on
                },
                {
                    No: 77,
                    Id: '21',
                    Doc: 'Y',
                    TestName: '$gt, key=val, count>5.5 POSTGRES getting error',
                    QueryParamsStr: 'customer_id>1.3',
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                if (!tab.tabSettings.ins === "postgresql") {
                                    expect(resp.status).true;
                                    resp.data.forEach( (res) => {
                                        expect(res.customer_id).not.equals(1);
                                    });
                                }
                            `,
                    // @formatter:on
                },
                {
                    No: 78,
                    Id: '22',
                    Doc: 'Y',
                    TestName: 'Use \'deep\' to get Deep data, with limit',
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
                        limit: 5,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            if (typeof ele.customer_id === 'array' && ele.customer_id.length>0) {
                                expect(ele.customer_id[0].category_id).to.be.oneOf([56572, 89355]);
                                expect(ele.customer_id[0]).to.not.have.any.keys('status');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 79,
                    Id: '23',
                    Doc: 'Y',
                    TestName: 'Limit, Skip, Sort, Find, Select',
                    Collection: 'products',
                    QueryParams: {
                        limit: 5,
                        sort: '-price,-id',
                        find: {
                            category_id: {
                                $in: [
                                    56572,
                                    89355,
                                    54108,
                                    74408,
                                ],
                            },
                        },
                        select: '-description,-image_url,-created_at,-status',
                        skip: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).equals(5);
                        let categories = [56572,89355, 54108, 74408];
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price>=resp.data[i+1].price).to.be.true;
                            expect(resp.data[i].id>=resp.data[i+1].id).to.be.true;
                            expect(resp.data[i]).to.not.have.property('description','image_url','created_at','status');
                            expect(categories).to.include(resp.data[i].category_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 80,
                    Id: '24',
                    Doc: 'NA',
                    TestName: 'first_name>NAME',
                    QueryParamsStr: 'first_name>ED',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 81,
                    Id: '25',
                    Doc: 'NA',
                    TestName: 'first_name>ED,NICK Comma \',\' convert above request in \'IN\' query',
                    QueryParamsStr: 'first_name>ED,NICK',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first_name).equals('NICK');
                        expect(resp.data[1].first_name).equals('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 82,
                    Id: '26',
                    Doc: 'NA',
                    TestName: 'first_name>ED NICK',
                    QueryParamsStr: 'first_name>ED NICK',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    TestName: 'Headers test cases',
                },
                {
                    No: 83,
                    Id: '27',
                    TestName: 'x-am-content-type-response',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain(['<?xml']);`,
                    // @formatter:on
                },
                {
                    No: 84,
                    Id: '28',
                    TestName: 'x-am-response-case',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `if(tab.tabSettings.ins==="mongodb"){expect(resp.data[0]).to.have.all.keys('customerId','firstName','id','lastName','lastUpdate','phone','pincode','shippingId');}else{expect(resp.data[0]).to.have.all.keys('customerId','firstName','lastName','lastUpdate','phone','pincode','shippingId');}`,
                    // @formatter:on
                },
                {
                    No: 85,
                    Id: '29',
                    TestName: 'x-am-response-object-type',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                        limit: 5,
                    },
                    Headers: {
                        'x-am-response-object-type': 'make_flat',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            if(! 'customer_id' in ele){
                              expect(ele).to.have.all.keys("customer_id_id",
                              "customer_id_name","customer_id_description",
                              "customer_id_image_url","customer_id_price",
                              "customer_id_category_id","customer_id_owner_id",
                              "customer_id_created_at","customer_id_status",
                              "first_name","last_name","phone","last_update",
                              "pincode","shipping_id")}
                          });
                    `,
                    // @formatter:on
                },
                {
                    No: 86,
                    Id: '30',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.property('meta');`,
                    // @formatter:on
                },
                {
                    TestName: 'Below Bunch of request testing cache reset or not (31-37)',
                },
                {
                    No: 87,
                    Id: '31',
                    TestName: 'Enable Cache',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = {
                            'instanceName': this.getInstanceNameForTestCase(tab, sheetSettings),
                            'databaseName': this.getDatabaseNameForTestCase(tab, sheetSettings),
                            'collectionName': this.getCollectionNameForTestCase(test, tab, sheetSettings),
                            'apiId': '__COLLECTION_SETTINGS__',
                            'user': ST.g.adminUser._id,
                            'instanceApiSettingCode': \`
                                import * as T from 'types';
                                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                                    enableCaching: true,
                                    amCanUseQueryApi: false,
                                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                    authProviders: [],
                                };
                                module.exports = instanceColSetting;
                            \`
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).true;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-32-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 88,
                    Id: '32',
                    TestName: 'RESPONSE > x-am-cache-control: api',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 89,
                    Id: '33',
                    TestName: 'RESPONSE > x-am-cache-control: cache',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('cache');`,
                    // @formatter:on
                },
                {
                    No: 90,
                    Id: '34',
                    TestName: 'SET > x-am-cache-control: reset_cache',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 91,
                    Id: '35',
                    TestName: 'SAVE Data Sample',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'MAAYUR',
                        last_name: 'PAATEL',
                        phone: 1023406789,
                        pincode: 989898,
                        shipping_id: 2,
                        last_update: '2006-02-15T04:34:33.827Z',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).eql('MAAYUR');`,
                    // @formatter:on
                },
                {
                    No: 92,
                    Id: '36',
                    TestName: 'After save new data the cache reset and it get refresh data through calling API RESPONSE > x-am-cache-control: api',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 93,
                    Id: '37',
                    TestName: 'Disable Cache',
                    Url: '/sites/instance-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['common-32-id'];
                        body={'instance':this.getInstanceIdForTestCase(tab,sheetSettings),'databaseName':this.getDatabaseNameForTestCase(tab,sheetSettings),'collectionName':this.getCollectionNameForTestCase(test,tab,sheetSettings),'user':ST.g.adminUser._id,'instanceApiSettingCode':"import * as T from 'types';\\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\\n    enableCaching: false,\\n    amCanUseQueryApi: false,\\n  apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\\n    authProviders: [],\\n\\n};\\nmodule.exports = instanceColSetting;"}

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).false;`,
                    // @formatter:on
                },
                {
                    No: 94,
                    Id: '37A',
                    TestName: 'Delete above instance-api-settings',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-32-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['common-32-id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['common-32-id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Get encrypted data (38-40)',
                },
                {
                    No: 95,
                    Id: '38',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    Method: 'post',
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
                            if (item.name === "S3 Service") this.temp['common-38-id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 96,
                    Id: '39',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gt(0);
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 97,
                    Id: '40',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).null;
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['common-38-id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'x-am-content-type-response (41-42)',
                },
                {
                    No: 98,
                    Id: '41',
                    TestName: 'x-am-content-type-response: text/yaml',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).to.contain('success: true');
                        expect(resp).to.contain('statusCode: 200');
                    `,
                    // @formatter:on
                },
                {
                    No: 99,
                    Id: '42',
                    TestName: 'x-am-content-type-response: application/octet-stream',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'application/octet-stream',
                    },
                },
                {
                    No: 100,
                    Id: '43',
                    TestName: 'x-am-response-case using in deep',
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
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `if(tab.tabSettings.ins==="mongodb"){expect(resp.data[0]).to.have.all.keys('customerId','firstName','id','lastName','lastUpdate','phone','pincode','shippingId');expect(resp.data[0].customerId).to.have.any.keys('categoryId','ownerId');}else{expect(resp.data[0]).to.have.all.keys('customerId','firstName','lastName','lastUpdate','phone','pincode','shippingId');}`,
                    // @formatter:on
                },
                {
                    No: 101,
                    Id: '44',
                    TestName: 'do not define \'t_key\' it will take primaryKey',
                    Collection: 'products',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res)=>{
                            if (res.owner_id.customer_id) {
                                expect(res.owner_id).to.have.property('customer_id');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 102,
                    Id: '45',
                    Doc: 'NA',
                    TestName: 'Give wrong field name in select',
                    QueryParams: {
                        select: 'userName',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [userName] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 103,
                    Id: '46',
                    Doc: 'Y',
                    TestName: 'Give pincode as string in the find',
                    QueryParams: {
                        find: {
                            pincode: '123456',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].pincode).eql(123456);`,
                    // @formatter:on
                },
                {
                    No: 104,
                    Id: '47',
                    Doc: 'Y',
                    TestName: 'Sort Decending order',
                    QueryParams: {
                        sort: '-pincode',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].pincode>=resp.data[i+1].pincode).to.be.true;
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 105,
                    Id: '48',
                    TestName: 'Test \'x-am-authorization\' error message',
                    Headers: {
                        'x-am-authorization': '',
                    },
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
                    No: 106,
                    Id: '49',
                    TestName: 'Test \'x-no-compression\' error message',
                    Headers: {
                        'x-no-compression': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value from ['true']");`,
                    // @formatter:on
                },
                {
                    No: 107,
                    Id: '50',
                    TestName: 'Test \'x-am-meta\' error message',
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
                    No: 108,
                    Id: '51',
                    TestName: 'Test \'x-am-content-type-response\' error message',
                    Headers: {
                        'x-am-content-type-response': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-content-type-response from ['application/json', 'text/xml', 'text/yaml', 'text/plain', 'text/html', 'application/octet-stream']");`,
                    // @formatter:on
                },
                {
                    No: 109,
                    Id: '52',
                    TestName: 'Test \'x-am-cache-control\' error message',
                    Headers: {
                        'x-am-cache-control': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-cache-control from ['reset_cache', 'no_action']");`,
                    // @formatter:on
                },
                {
                    No: 110,
                    Id: '53',
                    TestName: 'Test \'x-am-get-encrypted-data\' error message',
                    Headers: {
                        'x-am-get-encrypted-data': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-get-encrypted-data from ['no_encryption', 'get_only_encryption', 'get_data_and_encryption']");`,
                    // @formatter:on
                },
                {
                    No: 111,
                    Id: '54',
                    TestName: 'Test \'x-am-response-case\' error message',
                    Headers: {
                        'x-am-response-case': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-response-case from ['noChange', 'camelCase', 'capitalCase', 'constantCase', 'dotCase', 'headerCase', 'noCase', 'paramCase', 'pascalCase', 'pathCase', 'sentenceCase', 'snakeCase']");`,
                    // @formatter:on
                },
                {
                    No: 112,
                    Id: '55',
                    TestName: 'Test x-am-response-object-type\' error message',
                    Headers: {
                        'x-am-response-object-type': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-response-object-type from ['no_action', 'make_flat']");`,
                    // @formatter:on
                },
                {
                    No: 113,
                    Id: '56',
                    TestName: 'Sql-server must return number in phone,pincode',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res)=>{
                          expect(typeof(res.phone) === "number").true;
                          expect(typeof(res.pincode) === "number").true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 114,
                    Id: '57',
                    TestName: 'Give param values in array and get error',
                    QueryParams: {
                        pincode: [
                            100050,
                            111111,
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("pincode");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'For ticket 58',
                },
                {
                    No: 115,
                    Id: '58',
                    Doc: 'Y',
                    TestName: '$eq use in find',
                    QueryParams: {
                        find: {
                            first_name: {
                                $eq: 'JENNIFER',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.first_name).eql('JENNIFER');}`,
                    // @formatter:on
                },
                {
                    No: 116,
                    Id: '59',
                    Doc: 'Y',
                    TestName: '$in use in find',
                    QueryParams: {
                        find: {
                            first_name: {
                                $in: [
                                    'JENNIFER',
                                    'JOHNNY',
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(['JENNIFER','JOHNNY']).that.includes(item.first_name);}`,
                    // @formatter:on
                },
                {
                    No: 117,
                    Id: '60',
                    Doc: 'Y',
                    TestName: '$gt use in find',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $gt: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).gt(3);}`,
                    // @formatter:on
                },
                {
                    No: 118,
                    Id: '61',
                    Doc: 'Y',
                    TestName: '$gte use in find',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $gte: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).gte(3);}`,
                    // @formatter:on
                },
                {
                    No: 119,
                    Id: '62',
                    Doc: 'Y',
                    TestName: '$lt use in find',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $lt: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).lt(3);}`,
                    // @formatter:on
                },
                {
                    No: 120,
                    Id: '63',
                    Doc: 'Y',
                    TestName: '$lte use in find',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $lte: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).lte(3);}`,
                    // @formatter:on
                },
                {
                    No: 121,
                    Id: '64',
                    Doc: 'Y',
                    TestName: '$ne use in find',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $ne: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).not.eql(3);}`,
                    // @formatter:on
                },
                {
                    No: 122,
                    Id: '65',
                    Doc: 'Y',
                    TestName: '$nin use in find',
                    QueryParams: {
                        find: {
                            first_name: {
                                $nin: [
                                    'JENNIFER',
                                    'JOHNNY',
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(['JENNIFER','JOHNNY']).to.not.includes(item.first_name);}`,
                    // @formatter:on
                },
                {
                    TestName: '66 to 74 For ticket 485',
                },
                {
                    No: 123,
                    Id: '66',
                    TestName: 'Add Count, API settings',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-66-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 124,
                    Id: '67',
                    TestName: 'Add Collection setting, customers',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-66-id-1'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 125,
                    Id: '68',
                    TestName: 'Add Database setting, inventory',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-66-id-2'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 126,
                    Id: '69',
                    TestName: 'Add Pre/Post Hooks for the Count > customers > inventory',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5062']();`,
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
                    PostHook: `this.temp['common-69-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 127,
                    Id: '70',
                    TestName: 'Delete API Setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-66-id']);`,
                    // @formatter:on
                },
                {
                    No: 128,
                    Id: '71',
                    TestName: 'Delete Collection Setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-66-id-1']);`,
                    // @formatter:on
                },
                {
                    No: 129,
                    Id: '72',
                    TestName: 'Delete Database Setting',
                    Url: '/sites/instance-api-settings/$id',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-66-id-2']);`,
                    // @formatter:on
                },
                {
                    No: 130,
                    Id: '73',
                    TestName: 'Check the pre/post hooks are available or not',
                    Url: '/sites/instances/$admin_path/instance-api-list',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0].instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body[0].name = this.getCollectionNameForTestCase(test, tab, sheetSettings);
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let obj =_.find(resp.data, o=>o.name === "Count - schema");
                        expect(obj.codeVersions[0].preHooks.length).eql(1);
                        expect(obj.codeVersions[0].postHooks.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 131,
                    Id: '74',
                    TestName: 'Delete pre/post hooks for above API',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks = [];
                        body.postHooks = [];
                        finalUrl = finalUrl.replace('$id', this.temp['common-69-id']);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '75 to 79 For ticket 555',
                },
                {
                    No: 132,
                    Id: '75',
                    TestName: 'Update above Pre/Post hooks in of Count API. Add g.logger.log in Pre post hook and check it\'s coming or not in \'get-api-logs\' API',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5067']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        finalUrl = finalUrl.replace('$id', this.temp['common-69-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 133,
                    Id: '76',
                    TestName: 'Call Count API, of inventory > customer > count',
                    Method: 'post',
                    Params: '/count',
                    Body: {
                        find: {
                            pincode: 100050,
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-76'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 134,
                    Id: '77',
                    TestName: 'get-api-logs of the above API\'s Pre/Post hooks',
                    Url: '/sites/types/get-api-logs',
                    Method: 'post',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-76'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('Logs from Pre hook\\nLogs from Post hook');`,
                    // @formatter:on
                },
                {
                    No: 135,
                    Id: '78',
                    TestName: 'Delete pre/post hooks for above API',
                    Url: '/sites/instance-api-hooks/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.preHooks = [];
                        body.postHooks = [];
                        finalUrl = finalUrl.replace('$id', this.temp['common-69-id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 136,
                    Id: '79',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-69-id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Below test cases for reset cache after delete hook - Create Post hook in Get all API. - In Post hook we set output {hello:World} - Get_all Save Collection setting with caching:true - Hit Get all and we got {hello:world} in response - Now delete post hook - Hit Get all and we should not get {hello:world} - We should get all data of that collection - Again create Post hook - Hit get_all and expect {hello:world} - Again delete Post hook - Hit get_all and get all products data',
                },
                {
                    No: 137,
                    Id: '80',
                    TestName: 'Create Post hook in Get all API',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-80-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 138,
                    Id: '81',
                    TestName: 'Save collection setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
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
                    PostHook: `this.temp['common-81-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 139,
                    Id: '82',
                    TestName: 'Hit Get_all products table',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 140,
                    Id: '83',
                    TestName: 'Hit Get_all products table again and we will get \'cache\' in x-am-data-source',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("cache");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 141,
                    Id: '84',
                    TestName: 'Now delete post hook, so the redis cache should be reset',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-80-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log(this.temp['common-80-id']);`,
                    // @formatter:on
                },
                {
                    No: 142,
                    Id: '85',
                    TestName: 'Hit Get_all products table again and we will get \'api\' in x-am-data-source and get all products data',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 143,
                    Id: '86',
                    TestName: 'Hit Get_all products table again and we will get \'cache\' in x-am-data-source and get all products data',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("cache");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 144,
                    Id: '87',
                    TestName: 'Create Post hook again in Get all API',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-80-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 145,
                    Id: '88',
                    TestName: 'Hit Get_all products table and we expect {hello:world} in response',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 146,
                    Id: '89',
                    TestName: 'Now delete post hook, so the redis cache should be reset',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-80-id'];`,
                    // @formatter:on
                },
                {
                    No: 147,
                    Id: '90',
                    TestName: 'Hit Get_all products table again and we will get \'api\' in x-am-data-source and get all products data',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Another scenario with instance-api-hooks PUT method',
                },
                {
                    No: 148,
                    Id: '91',
                    TestName: 'Create Post hook in Get all API again',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-80-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 149,
                    Id: '92',
                    TestName: 'Hit Get_all products table',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 150,
                    Id: '93',
                    TestName: 'Hit Get_all products table again and we will get \'cache\' in x-am-data-source',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("cache");
                        expect(resp.data.hello).eql("world");
                    `,
                    // @formatter:on
                },
                {
                    No: 151,
                    Id: '94',
                    TestName: 'Update Instance-api-hooks, remove Post hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.postHooks = [];
                        finalUrl = finalUrl + this.temp['common-80-id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 152,
                    Id: '95',
                    TestName: 'Hit Get_all products table again and we will get \'api\' in x-am-data-source and get all products data',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(respHeaders['x-am-data-source']).eql("api");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 153,
                    Id: '96',
                    TestName: 'delete post hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-80-id'];`,
                    // @formatter:on
                },
                {
                    No: 154,
                    Id: '97',
                    TestName: 'Delete above collection setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-81-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '98 to 101 For ticket 565',
                },
                {
                    No: 155,
                    Id: '98',
                    TestName: 'Create Pre hook with Schema_Get_All call, So it will generate circular dependance',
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
                    PostHook: `this.temp['common-98-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 156,
                    Id: '99',
                    TestName: 'Call SCHEMA_GET_ALL',
                    Collection: 'products',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `this.temp['resString'] = "test -> " + tab.tabSettings.ins + " -> inventory -> " + this.getCollectionNameForTestCase(test, tab, sheetSettings) + " -> SCHEMA_GET_ALL";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].code).eql(500); expect(resp.errors[0].message).contains("Duplicate API calls or cycle detected while calling api [INSTANCES -> test");`,
                    // @formatter:on
                },
                {
                    No: 157,
                    Id: '100',
                    TestName: 'delete above hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-98-id'];`,
                    // @formatter:on
                },
                {
                    No: 158,
                    Id: '101',
                    TestName: 'Call SCHEMA_GET_ALL now it will work',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: '102 to 110 For ticket 572',
                },
                {
                    No: 159,
                    Id: '102',
                    TestName: 'Create Pre hook in Schema_Get_All, with return String',
                    Url: '/sites/instance-api-hooks',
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
                    No: 160,
                    Id: '103',
                    TestName: 'Call Schema_get_all and we got return String value from Pre_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 161,
                    Id: '104',
                    TestName: 'Update Pre hook in Schema_Get_All, with return null',
                    Url: '/sites/instance-api-hooks/',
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 162,
                    Id: '105',
                    TestName: 'Call Schema_get_all and we got return null value from Pre_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 163,
                    Id: '106',
                    TestName: 'update Post hook in Schema_Get_All, with return String',
                    Url: '/sites/instance-api-hooks/',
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
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 164,
                    Id: '107',
                    TestName: 'Call Schema_get_all and we got return String value from Post_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 165,
                    Id: '108',
                    TestName: 'Update Post hook in Schema_Get_All, with return null',
                    Url: '/sites/instance-api-hooks/',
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
                            `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 166,
                    Id: '109',
                    TestName: 'Call Schema_get_all and we got return null value from Post_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 167,
                    Id: '110',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-102-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '111 to 144 For ticket 538',
                },
                {
                    No: 168,
                    Id: '111',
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

                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(!!resp.data[0].first_name).eql(true);
                        expect(!!resp.data[0].last_name).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 169,
                    Id: '112',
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
                    No: 170,
                    Id: '113',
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
                    No: 171,
                    Id: '114',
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
                    No: 172,
                    Id: '115',
                    TestName: 'Create Pre & Post hooks in Schema_Get_All, with return g.req.auth values',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6005']();`,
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
                    PostHook: `this.temp['common-115-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 173,
                    Id: '116',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 174,
                    Id: '117',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 175,
                    Id: '118',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 176,
                    Id: '119',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 177,
                    Id: '120',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                    No: 178,
                    Id: '121',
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
                    No: 179,
                    Id: '122',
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
                    TestName: 'Add \'authTokenInfo\' in GET_ALL API setting',
                },
                {
                    No: 180,
                    Id: '123',
                    TestName: 'Add \'authTokenInfo\' in GET_ALL API setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("SCHEMA_GET_ALL");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 181,
                    Id: '124',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 182,
                    Id: '125',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 183,
                    Id: '126',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 184,
                    Id: '127',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 185,
                    Id: '128',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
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
                    No: 186,
                    Id: '129',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Add \'authTokenInfo\' in Customers Collection setting',
                },
                {
                    No: 187,
                    Id: '130',
                    TestName: 'Add \'authTokenInfo\' in Customers Collection setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__COLLECTION_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 188,
                    Id: '131',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 189,
                    Id: '132',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 190,
                    Id: '133',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 191,
                    Id: '134',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 192,
                    Id: '135',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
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
                    No: 193,
                    Id: '136',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Add \'authTokenInfo\' in Inventory Database setting',
                },
                {
                    No: 194,
                    Id: '137',
                    TestName: 'Add \'authTokenInfo\' in Inventory Database setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__DATABASE_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 195,
                    Id: '138',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 196,
                    Id: '139',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 197,
                    Id: '140',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 198,
                    Id: '141',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                        'x-google-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 199,
                    Id: '142',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                    PreHook: `test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];`,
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
                    No: 200,
                    Id: '143',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    No: 201,
                    Id: '144',
                    TestName: 'Delete above added hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-115-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '145 to 147 For ticket 529',
                },
                {
                    No: 202,
                    Id: '145',
                    TestName: 'Create Pre & Post hook in Schema_Get_All, with use of getSecret() method of system',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6017']();`,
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
                    PostHook: `this.temp['common-145-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 203,
                    Id: '146',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 200,
                    Success: true,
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
                    No: 204,
                    Id: '147',
                    TestName: 'Delete above instance-api-hooks',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-145-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '148 to 150 for ticket 514',
                },
                {
                    No: 205,
                    Id: '148',
                    TestName: 'use Find in Get_all with use \'_id.price\'',
                    Collection: 'managers',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {finalUrl = finalUrl + "?find={'_id.salary':{'$gt':10},'_id.name':{'$ne':'Bhavesh'}}";}
                        else {finalUrl = finalUrl + "?find={'id.salary':{'$gt':10},'id.name':{'$ne':'Bhavesh'}}";}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.salary).gte(10);
                            expect(item.name).to.not.eql("Bhavesh");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 206,
                    Id: '149',
                    TestName: 'use deep check `_id.manager_id.name`',
                    Collection: 'managers',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {finalUrl = finalUrl + "?find={'_id.manager_id.name':'GRACE'}";}
                        else {finalUrl = finalUrl + "?find={'id.manager_id.name':'GRACE'}";}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].name).eql("CHRISTIAN");
                        expect(resp.data[0].salary).eql(103);
                        if (tab.tabSettings.ins==="mongodb") {expect(resp.data[0].manager_id).eql('607f191e810c19729de860e2');}
                        else {expect(resp.data[0].manager_id).eql(2);}
                    `,
                    // @formatter:on
                },
                {
                    No: 207,
                    Id: '150',
                    TestName: 'use deep check `_id.manager_id.name` with other query',
                    Collection: 'managers',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {finalUrl = finalUrl + "?find={'_id.manager_id.name':'GRACE','salary':{'$gt':75}}";}
                        else {finalUrl = finalUrl + "?find={'id.manager_id.name':'GRACE','salary':{'$gt':75}}";}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].name).eql("CHRISTIAN");
                        expect(resp.data[0].salary).gt(75);
                        if (tab.tabSettings.ins==="mongodb") {expect(resp.data[0].manager_id).eql('607f191e810c19729de860e2');}
                        else {expect(resp.data[0].manager_id).eql(2);}
                    `,
                    // @formatter:on
                },
                {
                    TestName: '151 to 155 for ticket 700',
                },
                {
                    No: 208,
                    Id: '151',
                    TestName: 'Deep with only given the source_key name',
                    Collection: 'products',
                    QueryParams: {
                        deep: 'owner_id',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].owner_id).have.any.key('customer_id');`,
                    // @formatter:on
                },
                {
                    No: 209,
                    Id: '152',
                    TestName: 'Double Deep with only given the source_key name',
                    Collection: 'products',
                    QueryParams: {
                        deep: 'owner_id, owner_id.shipping_id',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].owner_id.shipping_id).have.any.key('total');`,
                    // @formatter:on
                },
                {
                    No: 210,
                    Id: '153',
                    TestName: 'Get data and error if we provide single column name which is wrong',
                    Collection: 'products',
                    QueryParams: {
                        deep: 'asdf',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].field).eql('asdf');
                        expect(resp.errors[0].message).contains("Unable to find property 'asdf' in schema of");
                    `,
                    // @formatter:on
                },
                {
                    No: 211,
                    Id: '154',
                    TestName: 'Get data and error if we provide one right column name and another wrong column name',
                    Collection: 'products',
                    QueryParams: {
                        deep: 'owner_id, customer_id',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].field).eql('customer_id');
                        expect(resp.errors[0].message).contains("Unable to find property 'customer_id' in schema of");
                    `,
                    // @formatter:on
                },
                {
                    No: 212,
                    Id: '155',
                    TestName: 'Get error if we do not provide the deep details(ins,col,db) in the collection schema',
                    Collection: 'products',
                    QueryParams: {
                        deep: 'owner_id, owner_id.last_name',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].owner_id).have.any.key('customer_id');
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).contains("Unable to find collection for s_key:'owner_id.last_name', You can provide it in schema or deep by 't_col' property.");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 728',
                },
                {
                    No: 213,
                    Id: '156',
                    TestName: 'Jyare aapde GET_ALL ma deep ma kai pan khotu aapyu hoy to e error mare che. Pan jo e time aapde getTotalCount:true aapyu hoy to e deep vadi error and getTotalCount ni value and data aava joie',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+'?getTotalCount=true&deep=[{"s_key": "customer_id","t_col": "productss","t_key": "owner_id"}]';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(resp.totalCount).gte(1);
                        expect(resp.errors[0].message).contains("Unable to find schema for ");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Operations performs on date',
                },
                {
                    No: 214,
                    Id: '157',
                    TestName: 'Update last_update in some data',
                    Method: 'PUT',
                    Params: '/update-many',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 215,
                    Id: '158',
                    TestName: '$gt operation on date with QUERY API',
                    Method: 'post',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8009']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].last_update).contains("2023-08-31T04:13:59");
                        expect(resp.data[0].first_name).eql("ED");
                        expect(resp.data[1].last_update).contains("2023-08-31T04:13:59");
                        expect(resp.data[1].first_name).eql("MATTHEW");
                    `,
                    // @formatter:on
                },
                {
                    No: 216,
                    Id: '159',
                    TestName: '$gt operation on date with GET_ALL API',
                },
                {
                    No: 217,
                    Id: '501',
                    TestName: 'Revert All above changes DELETE',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            customer_id: {
                                $gt: 10,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRowsCount).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 218,
                    Id: '502',
                    TestName: 'Get all data to test above test',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.customer_id).not.to.be.gt(10);
                        });
                        expect(resp.data.length).eql(10);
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
                    No: 219,
                    Id: '1',
                    TestName: 'Inherit access of array',
                    Collection: 'products',
                    QueryParamsStr: 'attributes.color.0=red',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].attributes.color[0]).equals('red');`,
                    // @formatter:on
                },
                {
                    TestName: 'inherit access of boolean In web its working but in test case its not working',
                    Collection: 'products',
                    QueryParamsStr: 'shipping.isFreeShipping=true',
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].shipping.isFreeShipping).to.be.true;`,
                    // @formatter:on
                },
                {
                    No: 220,
                    Id: '3',
                    TestName: 'Save single object to test below',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'Eva',
                        last_name: 'Reece',
                        last_update: '2021-09-08T09:38:43.535Z',
                        customer_id: 250,
                        phone: 48541216312,
                        shipping_id: 8,
                        pincode: 385689,
                    },
                    StatusCode: 201,
                },
                {
                    No: 221,
                    Id: '4',
                    TestName: 'get deep in inherit key',
                    Collection: 'products',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'attributes.size',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].attributes.size.customer_id).eql(250);`,
                    // @formatter:on
                },
                {
                    TestName: '5 to 38 For ticket 538',
                },
                {
                    No: 222,
                    Id: '5',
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
                    No: 223,
                    Id: '6',
                    TestName: 'Get token from customers collection, which is correct and required',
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
                    No: 224,
                    Id: '7',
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
                    No: 225,
                    Id: '8',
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
                    No: 226,
                    Id: '9',
                    TestName: 'Create Pre & Post hooks in Gen_Get_All, with return g.req.auth values',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "GEN_GET_ALL";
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
                    PostHook: `this.temp['common-115-id'] = resp.data._id`,
                    // @formatter:on
                },
                {
                    No: 227,
                    Id: '10',
                    TestName: 'Call Gen_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('schema', 'gen');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 228,
                    Id: '11',
                    TestName: 'Now provide x-am-user-authorization and Call Gen_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 229,
                    Id: '12',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Gen_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 230,
                    Id: '13',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Gen_get_all and we got error of x-azure-authorization',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 231,
                    Id: '14',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Gen_get_all and we got success data',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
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
                    No: 232,
                    Id: '15',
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
                    No: 233,
                    Id: '16',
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
                    TestName: 'Add \'authTokenInfo\' in GET_ALL API setting',
                },
                {
                    No: 234,
                    Id: '17',
                    TestName: 'Add \'authTokenInfo\' in GET_ALL API setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "GEN_GET_ALL";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("GEN_GET_ALL");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 235,
                    Id: '18',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('schema', 'gen');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 236,
                    Id: '19',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 237,
                    Id: '20',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 238,
                    Id: '21',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 239,
                    Id: '22',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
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
                    No: 240,
                    Id: '23',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Add \'authTokenInfo\' in Customers Collection setting',
                },
                {
                    No: 241,
                    Id: '24',
                    TestName: 'Add \'authTokenInfo\' in Customers Collection setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__COLLECTION_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 242,
                    Id: '25',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('schema', 'gen');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 243,
                    Id: '26',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 244,
                    Id: '27',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 245,
                    Id: '28',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 246,
                    Id: '29',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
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
                    No: 247,
                    Id: '30',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Add \'authTokenInfo\' in Inventory Database setting',
                },
                {
                    No: 248,
                    Id: '31',
                    TestName: 'Add \'authTokenInfo\' in Inventory Database setting',
                    Url: '/sites/instance-api-settings',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql("__DATABASE_SETTINGS__");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-124'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 249,
                    Id: '32',
                    TestName: 'Call Schema_get_all and we got error of x-am-user-authorization',
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('schema', 'gen');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-am-user-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 250,
                    Id: '33',
                    TestName: 'Now provide x-am-user-authorization and Call Schema_get_all and we got error of x-aws-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-aws-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 251,
                    Id: '34',
                    TestName: 'Now provide x-am-user-authorization & x-aws-authorization and Call Schema_get_all and we got error of x-google-authorization',
                    Headers: {
                        'x-am-user-authorization': '',
                        'x-aws-authorization': 'abcd_6666666666',
                    },
                    StatusCode: 401,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-google-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 252,
                    Id: '35',
                    TestName: 'Now provide x-am-user-authorization, AWS & GOOGLE authorization and Call Schema_get_all and we got error of x-azure-authorization',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'x-azure-authorization' token in request headers.");`,
                    // @formatter:on
                },
                {
                    No: 253,
                    Id: '36',
                    TestName: 'Now provide x-am-user-authorization, AWS, GOOGLE & AZURE authorization and Call Schema_get_all and we got success data',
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
                        test.Headers['x-am-user-authorization'] = this.temp['AM_DB_token_customers'];
                        finalUrl = finalUrl.replace('schema', 'gen');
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
                    No: 254,
                    Id: '37',
                    TestName: 'Delete API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-124'];`,
                    // @formatter:on
                },
                {
                    No: 255,
                    Id: '38',
                    TestName: 'Delete above added hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['common-115-id'];`,
                    // @formatter:on
                },
                {
                    No: 256,
                    Id: '101',
                    TestName: 'Revert All above changes DELETE',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            customer_id: {
                                $gt: 10,
                            },
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 257,
                    Id: '102',
                    TestName: 'Get all data to test above test',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                resp.data.forEach((ele)=>{
                                    expect(ele.customer_id).not.to.be.gt(10);
                                });
                                expect(resp.data.length).eql(10);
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
            },
            tests: [
                {
                    No: 258,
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
                    No: 259,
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
                    PostHook: `
                        testGlobals.token = this.temp.token;
                        delete this.temp.token;
                    `,
                    // @formatter:on
                },
                {
                    No: 260,
                    Id: '3',
                    TestName: 'Add limit:0 query parameter and get empty data array (BUG)',
                    QueryParams: {
                        limit: 0,
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).eql(undefined);
                        expect(resp.errors[0].message).equals('You can provide limit value as positive number greater than or equal to 1.');
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Case sensetive first_name value should not working',
                    QueryParams: {
                        first_name: 'penelope',
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 0,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).equals(0);`,
                    // @formatter:on
                },
                {
                    No: 261,
                    Id: '5',
                    TestName: 'case sensetive key name LIMIT',
                    QueryParams: {
                        LIMIT: 1,
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).equals("LIMIT");
                        expect(resp.errors[0].type).equals("schemaKeyNotFound");
                        expect(resp.errors[0].message).contains("Unable to find property 'LIMIT' in schema of");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '6,7,8 For ticket 118',
                },
                {
                    No: 262,
                    Id: '6',
                    TestName: 'give wrong key name in find',
                    QueryParams: {
                        find: {
                            first_namee: 'Bhavesh',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).equals("first_namee");
                        expect(resp.errors[0].type).equals("schemaKeyNotFound");
                    `,
                    // @formatter:on
                },
                {
                    No: 263,
                    Id: '7',
                    TestName: 'empty select array',
                    QueryParams: {
                        select: '[]',
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Please provide select value as comma separated string or object.");`,
                    // @formatter:on
                },
                {
                    No: 264,
                    Id: '8',
                    TestName: 'deep without s_key value',
                    QueryParams: {
                        deep: [
                            {
                                s_key: '',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Please provide required 's_key' value as valid source column name as string.");`,
                    // @formatter:on
                },
                {
                    No: 265,
                    Id: '8A',
                    TestName: 'deep without t_col value',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'last_name',
                                t_col: '',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).equals("Unable to find collection for s_key:'last_name', You can provide it in schema or deep by 't_col' property.");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 266,
                    Id: '8B',
                    TestName: 'deep with wrong source key name',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'customer_idd',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 2,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find property 'customer_idd' in schema of");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[1].code).eql(400);
                        expect(resp.errors[1].message).eql("Unable to find collection for s_key:'customer_idd', You can provide it in schema or deep by 't_col' property.");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 267,
                    Id: '8C',
                    TestName: 'deep with wrong target column key name',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'orderss',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find schema for");
                        expect(resp.data.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 268,
                    Id: '9',
                    TestName: 'schema not create of collection',
                    Collection: 'myCollection',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'myKey',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).equals(400);
                        expect(resp.errors[0].message).contains("Schema is not defined for this collection");
                    `,
                    // @formatter:on
                },
                {
                    No: 269,
                    Id: '10',
                    TestName: 'Invalid given type in query param',
                    QueryParamsStr: 'pincode=[111111,222222]',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).equals('invalidValue');
                        expect(resp.errors[0].field).equals('pincode');
                        expect(resp.errors[0].message).contains('Invalid value in');
                    `,
                    // @formatter:on
                },
                {
                    No: 270,
                    Id: '11',
                    TestName: 'In deep give wrong S_KEY',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'owner_idd',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Unable to find property');`,
                    // @formatter:on
                },
                {
                    No: 271,
                    Id: '12',
                    TestName: 'In deep do not give any key:value',
                    QueryParams: {
                        deep: [
                            {},
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 272,
                    Id: '13',
                    TestName: 'Deep without t_col',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'last_name',
                            },
                        ],
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Unable to find collection for s_key');`,
                    // @formatter:on
                },
                {
                    No: 273,
                    Id: '14',
                    TestName: 'Give float value to limit',
                    QueryParams: {
                        limit: 1.2,
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Please provide limit value as integer');`,
                    // @formatter:on
                },
                {
                    No: 274,
                    Id: '15',
                    TestName: 'Give wrong pincode as string in the find',
                    QueryParams: {
                        find: {
                            pincode: 'asdf',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Invalid number in');`,
                    // @formatter:on
                },
                {
                    No: 275,
                    Id: '16',
                    TestName: 'Give wrong key name in sort',
                    QueryParams: {
                        sort: 123,
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if(!tab.tabSettings.ins === "mongodb") {
                          expect(resp.errors[0].message).contain('Unknown column');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 276,
                    Id: '17',
                    TestName: 'Give wrong property name',
                    QueryParams: {
                        sortt: 'pincode',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contain("Unable to find property 'sortt' in schema of");
                        expect(resp.errors[0].field).eql("sortt");
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 277,
                    Id: '18',
                    TestName: 'Give value as, customer_id>asdf',
                    QueryParamsStr: 'customer_id>asdf',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('is not a valid number for key');`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
