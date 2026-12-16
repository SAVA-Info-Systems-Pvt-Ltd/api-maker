import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'GEN DB INSTANCE APIS',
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
                    TestName: '1-51 for GEN_GET_ALL',
                },
                {
                    No: 944,
                    Id: '1',
                    TestName: 'Simply Get All',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(1);`,
                    // @formatter:on
                },
                {
                    No: 945,
                    Id: '2',
                    TestName: 'Get with query parameter and get multiple data',
                    Method: 'get',
                    QueryParams: {
                        first_name: 'PENELOPE',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).eql('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 946,
                    Id: '3',
                    TestName: 'Add limit query parameter and get limited data',
                    Method: 'get',
                    QueryParams: {
                        limit: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 2,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 947,
                    Id: '4',
                    TestName: 'Add multiple sort query parameter and get only selected columns data',
                    Method: 'get',
                    QueryParams: {
                        select: 'first_name, last_name, phone',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).to.have.property('first_name');
                        expect(resp.data[0]).to.have.property('last_name');
                        expect(resp.data[0]).to.have.property('phone');
                    `,
                    // @formatter:on
                },
                {
                    No: 948,
                    Id: '5',
                    TestName: 'find query parameter and get data',
                    Method: 'get',
                    QueryParams: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 949,
                    Id: '6',
                    TestName: 'Give wrong query parameter name and get error (BUG)',
                    Method: 'get',
                    QueryParams: {
                        find: {
                            first_namee: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 950,
                    Id: '7',
                    TestName: '$eq, key=val, type=public',
                    Method: 'get',
                    QueryParamsStr: 'customer_id=3',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).equals(3);`,
                    // @formatter:on
                },
                {
                    No: 951,
                    Id: '8',
                    TestName: '$gt, key>val, count>5',
                    Method: 'get',
                    QueryParamsStr: 'customer_id>3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 952,
                    Id: '9',
                    TestName: '$gte, key>=val, rating>=9.5',
                    Method: 'get',
                    QueryParamsStr: 'customer_id>=3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 953,
                    Id: '10',
                    TestName: '$lt, key>val, createdAt<2016-01-01',
                    Method: 'get',
                    QueryParamsStr: 'customer_id>3&phone<5123456789',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        expect(resp.data[0].customer_id).equals(4);
                        expect(resp.data[1].customer_id).equals(5);
                    `,
                    // @formatter:on
                },
                {
                    No: 954,
                    Id: '11',
                    TestName: '$lte, key<=val, score<=-5',
                    Method: 'get',
                    QueryParamsStr: 'customer_id>3&phone<=5123456789',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 3,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 955,
                    Id: '12',
                    TestName: '$ne, key!=val, status!=success',
                    Method: 'get',
                    QueryParamsStr: 'first_name!=JENNIFER',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 956,
                    Id: '13',
                    TestName: '$nin, key!=val1,val2, lang!=fr,en',
                    Method: 'get',
                    QueryParamsStr: 'first_name!=JENNIFER,PENELOPE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 957,
                    Id: '14',
                    TestName: '$gt, key=val, count>5.5 POSTGRES getting error',
                    Method: 'get',
                    QueryParamsStr: 'customer_id>1.3',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if(!tab.tabSettings.ins === "postgresql") {
                            expect(resp.status).true;
                            resp.data.forEach((res)=>{
                            expect(res.customer_id).not.equals(1);
                            });
                        }

                    `,
                    // @formatter:on
                },
                {
                    No: 958,
                    Id: '15',
                    TestName: 'Use \'deep\' to get Deep data, with limit',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 959,
                    Id: '16',
                    TestName: 'Limit, Skip, Sort, Find, Select',
                    Collection: 'products',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 960,
                    Id: '17',
                    TestName: 'first_name>NAME',
                    Method: 'get',
                    QueryParamsStr: 'first_name>ED',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 961,
                    Id: '18',
                    TestName: 'first_name>ED,NICK Comma \',\' convert above request in \'IN\' query',
                    Method: 'get',
                    QueryParamsStr: 'first_name>ED,NICK',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first_name).equals('NICK');
                        expect(resp.data[1].first_name).equals('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 962,
                    Id: '19',
                    TestName: 'first_name>ED NICK',
                    Method: 'get',
                    QueryParamsStr: 'first_name>ED NICK',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                },
                {
                    TestName: 'Headers test cases',
                },
                {
                    No: 963,
                    Id: '20',
                    TestName: 'x-am-content-type-response',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain(['<?xml']);`,
                    // @formatter:on
                },
                {
                    No: 964,
                    Id: '21',
                    TestName: 'x-am-response-case',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `if(tab.tabSettings.ins==="mongodb"){expect(resp.data[0]).to.have.all.keys('customerId','firstName','id','lastName','lastUpdate','phone','pincode','shippingId');}else{expect(resp.data[0]).to.have.all.keys('customerId','firstName','lastName','lastUpdate','phone','pincode','shippingId');}`,
                    // @formatter:on
                },
                {
                    No: 965,
                    Id: '22',
                    TestName: 'x-am-response-object-type',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 966,
                    Id: '23',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.property('meta');`,
                    // @formatter:on
                },
                {
                    TestName: 'Below Bunch of request testing cache reset or not',
                },
                {
                    No: 967,
                    Id: '24',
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
                    No: 968,
                    Id: '25',
                    TestName: 'RESPONSE > x-am-cache-control: api',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 969,
                    Id: '26',
                    TestName: 'RESPONSE > x-am-cache-control: cache',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('cache');`,
                    // @formatter:on
                },
                {
                    No: 970,
                    Id: '27',
                    TestName: 'SET > x-am-cache-control: reset_cache',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 971,
                    Id: '28',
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
                    No: 972,
                    Id: '29',
                    TestName: 'After save new data the cache reset and it get refresh data through calling API RESPONSE > x-am-cache-control: api',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).equals('api');`,
                    // @formatter:on
                },
                {
                    No: 973,
                    Id: '30',
                    TestName: 'Disable Cache',
                    Url: '/sites/instance-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['common-32-id'];
                        body={'instanceName':this.getInstanceNameForTestCase(tab,sheetSettings),'databaseName':this.getDatabaseNameForTestCase(tab,sheetSettings),'collectionName':this.getCollectionNameForTestCase(test,tab,sheetSettings),'user':ST.g.adminUser._id,'instanceApiSettingCode':"import * as T from 'types';\\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\\n    enableCaching: false,\\n    amCanUseQueryApi: false,\\n  apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\\n    authProviders: [],\\n\\n};\\nmodule.exports = instanceColSetting;"}

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.enableCaching).false;`,
                    // @formatter:on
                },
                {
                    No: 974,
                    Id: '31',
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
                    No: 975,
                    Id: '28A',
                    TestName: 'Delete 28 number saved data',
                    Method: 'delete',
                    Params: '/MAAYUR/first_name',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                },
                {
                    TestName: 'Get encrypted data',
                },
                {
                    No: 976,
                    Id: '32',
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
                    No: 977,
                    Id: '33',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    Method: 'get',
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
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gt(0);
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 978,
                    Id: '34',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    Method: 'get',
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
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                    `,
                    // @formatter:on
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
                    TestName: 'x-am-content-type-response',
                },
                {
                    No: 979,
                    Id: '35',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).to.contain('success: true');
                        expect(resp).to.contain('statusCode: 200');
                    `,
                    // @formatter:on
                },
                {
                    No: 980,
                    Id: '36',
                    TestName: 'x-am-content-type-response: application/octet-stream',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-content-type-response': 'application/octet-stream',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                },
                {
                    No: 981,
                    Id: '37',
                    TestName: 'x-am-response-case using in deep',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `if(tab.tabSettings.ins==="mongodb"){expect(resp.data[0]).to.have.all.keys('customerId','firstName','id','lastName','lastUpdate','phone','pincode','shippingId');expect(resp.data[0].customerId).to.have.any.keys('categoryId','ownerId');}else{expect(resp.data[0]).to.have.all.keys('customerId','firstName','lastName','lastUpdate','phone','pincode','shippingId');}`,
                    // @formatter:on
                },
                {
                    No: 982,
                    Id: '38',
                    TestName: 'do not define \'t_key\' it will take primaryKey',
                    Collection: 'products',
                    Method: 'get',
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
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 983,
                    Id: '39',
                    TestName: 'Give wrong field name in select',
                    Method: 'get',
                    QueryParams: {
                        select: 'userName',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res)=>{
                          if(tab.tabSettings.ins === "mongodb") {
                            expect(res).to.have.property('_id');
                          } else {
                            expect(res).to.have.property('customer_id');
                          }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 984,
                    Id: '40',
                    TestName: 'Give pincode as string in the find',
                    Method: 'get',
                    QueryParams: {
                        find: {
                            pincode: '100050',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 985,
                    Id: '41',
                    TestName: 'Sort Decending order',
                    Method: 'get',
                    QueryParams: {
                        sort: '-pincode',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 986,
                    Id: '42',
                    TestName: 'Test \'x-am-authorization\' error message',
                    Method: 'get',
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
                        finalUrl = finalUrl.replace("schema","gen");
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
                    No: 987,
                    Id: '43',
                    TestName: 'Test \'x-no-compression\' error message',
                    Method: 'get',
                    Headers: {
                        'x-no-compression': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value from ['true']");`,
                    // @formatter:on
                },
                {
                    No: 988,
                    Id: '44',
                    TestName: 'Test \'x-am-meta\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-meta': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("For x-am-meta header, please provide 'true' to get meta info and 'false' to avoid meta info.");`,
                    // @formatter:on
                },
                {
                    No: 989,
                    Id: '45',
                    TestName: 'Test \'x-am-content-type-response\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-content-type-response': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-content-type-response from ['application/json', 'text/xml', 'text/yaml', 'text/plain', 'text/html', 'application/octet-stream']");`,
                    // @formatter:on
                },
                {
                    No: 990,
                    Id: '46',
                    TestName: 'Test \'x-am-cache-control\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-cache-control': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-cache-control from ['reset_cache', 'no_action']");`,
                    // @formatter:on
                },
                {
                    No: 991,
                    Id: '47',
                    TestName: 'Test \'x-am-get-encrypted-data\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-get-encrypted-data': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-get-encrypted-data from ['no_encryption', 'get_only_encryption', 'get_data_and_encryption']");`,
                    // @formatter:on
                },
                {
                    No: 992,
                    Id: '48',
                    TestName: 'Test \'x-am-response-case\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-response-case': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-response-case from ['noChange', 'camelCase', 'capitalCase', 'constantCase', 'dotCase', 'headerCase', 'noCase', 'paramCase', 'pascalCase', 'pathCase', 'sentenceCase', 'snakeCase']");`,
                    // @formatter:on
                },
                {
                    No: 993,
                    Id: '49',
                    TestName: 'Test x-am-response-object-type\' error message',
                    Method: 'get',
                    Headers: {
                        'x-am-response-object-type': 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid header value for x-am-response-object-type from ['no_action', 'make_flat']");`,
                    // @formatter:on
                },
                {
                    No: 994,
                    Id: '50',
                    TestName: 'Sql-server must return number in phone,pincode',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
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
                    No: 995,
                    Id: '51',
                    TestName: 'Give param values in array and get error',
                    Method: 'get',
                    QueryParams: {
                        pincode: [
                            100050,
                            111111,
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    TestName: '52 to 70 for ticket 459',
                },
                {
                    No: 996,
                    Id: '52',
                    TestName: 'In gen API we can save multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4043']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                        finalUrl = finalUrl + "/save-single-or-multiple";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.ages).eql(body.ages);`,
                    // @formatter:on
                },
                {
                    No: 997,
                    Id: '53',
                    TestName: 'Use Query to find which is saved in 52 number test case using Query for get data',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.ages).eql(body.ages);`,
                    // @formatter:on
                },
                {
                    No: 998,
                    Id: '54',
                    TestName: 'Use GET_ALL to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                        finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\`
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].ages[0].age).eql(15);
                        expect(resp.data[0].ages[0].birth_year).eql(1989);
                        expect(resp.data[0].ages[0].country_id).eql(789);
                        expect(resp.data[0].ages[1]).eql(50);
                        expect(resp.data[0].ages[2]).eql(60);
                    `,
                    // @formatter:on
                },
                {
                    No: 999,
                    Id: '55',
                    TestName: 'Use Aggregate to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/aggregate',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].ages).eql(body[0].$match.ages);`,
                    // @formatter:on
                },
                {
                    No: 1000,
                    Id: '56',
                    TestName: 'Use count to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/count',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 1001,
                    Id: '57',
                    TestName: 'Use Distinct to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    Params: '/distinct/ages/',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                        finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\`
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].ages[0].age).eql(15);
                        expect(resp.data[0].ages[0].birth_year).eql(1989);
                        expect(resp.data[0].ages[0].country_id).eql(789);
                        expect(resp.data[0].ages[1]).eql(50);
                        expect(resp.data[0].ages[2]).eql(60);
                    `,
                    // @formatter:on
                },
                {
                    No: 1002,
                    Id: '58',
                    TestName: 'Use GetAllStream to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    Params: '/stream',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("schema","gen");
                        finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\`
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].ages[0].age).eql(15);
                        expect(resp.data[0].ages[0].birth_year).eql(1989);
                        expect(resp.data[0].ages[0].country_id).eql(789);
                        expect(resp.data[0].ages[1]).eql(50);
                        expect(resp.data[0].ages[2]).eql(60);
                    `,
                    // @formatter:on
                },
                {
                    No: 1003,
                    Id: '59',
                    TestName: 'Use QueryStream to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query-stream',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.ages).eql(body.ages);`,
                    // @formatter:on
                },
                {
                    No: 1004,
                    Id: '60',
                    TestName: 'Use Distinct_Post to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/distinct/ages/',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.ages).eql(body.ages);`,
                    // @formatter:on
                },
                {
                    No: 1005,
                    Id: '61',
                    TestName: 'Use RemoveByQuery to delete multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query/delete',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema","gen"); body.returnData = true;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedRows[0].ages).eql(body.find.ages);`,
                    // @formatter:on
                },
                {
                    No: 1006,
                    Id: '62',
                    TestName: 'Use Query to find which is saved in 52 number test case using Query for get data',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1007,
                    Id: '63',
                    TestName: 'Use GET_ALL to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\` `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1008,
                    Id: '64',
                    TestName: 'Use Aggregate to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/aggregate',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4045']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1009,
                    Id: '65',
                    TestName: 'Use count to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/count',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1010,
                    Id: '66',
                    TestName: 'Use Distinct to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    Params: '/distinct/ages/',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\` `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1011,
                    Id: '67',
                    TestName: 'Use GetAllStream to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    Params: '/stream',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + \`?find={"ages":[{"age":15,"birth_year":1989,"country_id":789},50,60]}\` `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1012,
                    Id: '68',
                    TestName: 'Use QueryStream to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query-stream',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1013,
                    Id: '69',
                    TestName: 'Use Distinct_Post to find multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/distinct/ages/',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
                    // @formatter:on
                },
                {
                    No: 1014,
                    Id: '70',
                    TestName: 'Use RemoveByQuery to delete multiple type in single array',
                    Collection: 'array_operation_tests',
                    Method: 'post',
                    Params: '/query/delete',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4044']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("All data types of array are not same for field 'ages'.");`,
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
            tests: [],
        },
    ],
};

export default data;
