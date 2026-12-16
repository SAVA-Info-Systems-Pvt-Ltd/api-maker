import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'BULK INSERT POST',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb'],
        db: 'inventory',
        col: 'branches',
        method: 'post',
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
                    No: 278,
                    Id: '1',
                    Docs: 'NA',
                    TestName: 'External: Generate Post Data',
                    Url: '/sites/instances/generate-payload-for-api',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body = require('../data/ts/Body1').default['1001'](tab);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        this.temp.nextBody = resp.data;
                        this.temp.nextBody.customer_id = 511;
                        this.temp.nextBody.phone = 1234567890;
                    `,
                    // @formatter:on
                },
                {
                    No: 279,
                    Id: '2',
                    Docs: 'Y',
                    TestName: 'Save',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp.nextBody;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        this.temp.response_customer_id = resp.data.customer_id
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp.nextBody;`,
                    // @formatter:on
                },
                {
                    No: 280,
                    Id: '3',
                    Docs: 'NA',
                    TestName: 'Get Saved Row',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: ` finalUrl = finalUrl + "?customer_id=" + this.temp.response_customer_id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).eql(this.temp.response_customer_id);
                        delete this.temp.response_customer_id;
                    `,
                    // @formatter:on
                },
                {
                    No: 281,
                    Id: '4',
                    Docs: 'NA',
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
                    No: 282,
                    Id: '5',
                    Docs: 'NA',
                    TestName: 'Get Saved Row Again',
                    Method: 'get',
                    QueryParams: {
                        customer_id: 11,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 0,
                },
                {
                    No: 283,
                    Id: '6',
                    Docs: 'Y',
                    TestName: 'Bulk Insert multiple records',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1000']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    DataCount: 2,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first_name).equals('JAMES');
                        expect(resp.data[1].first_name).equals('JAMES2');
                        expect(resp.data[0].last_update.indexOf('2006-02-15')).gte(0);
                        expect(resp.data[1].last_update.indexOf('2006-02-14')).gte(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 284,
                    Id: '7',
                    Docs: 'NA',
                    TestName: 'External: Generate Post Data Multiple',
                    Url: '/sites/instances/generate-payload-for-api',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = require('../data/ts/Body1').default['1001'](tab);
                        body.type = "ARRAY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `this.temp.nextBody = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 285,
                    Id: '8',
                    Docs: 'Y',
                    TestName: 'Save Multiple with select few columns in response',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    QueryParams: {
                        select: 'first_name, customer_id',
                    },
                    Body: [
                        {
                            first_name: 'Mylene',
                            last_name: 'Theodore',
                            phone: 12085731863,
                            last_update: '2022-01-02T23:58:18.625Z',
                            pincode: 57386,
                            shipping_id: 66750,
                        },
                        {
                            first_name: 'Jerrod',
                            last_name: 'Deanna',
                            phone: 12497491190,
                            last_update: '2022-01-03T07:33:30.476Z',
                            pincode: 87751,
                            shipping_id: 49288,
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        // mongodb has _id extra so lte 3 is used
                        expect(Object.keys(resp.data[0]).length).lte(3, 'Found more fields in response');
                        expect(Object.keys(resp.data[1]).length).lte(3);
                        delete this.temp.nextBody;
                    `,
                    // @formatter:on
                },
                {
                    No: 286,
                    Id: '9',
                    Docs: 'Y',
                    TestName: 'Save Multiple with primary autogenerate key',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1002']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 287,
                    Id: '10',
                    Docs: 'Y',
                    TestName: 'Save Multiple, in that payload one object has primary_key and another has no primary_key',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1003']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            delete body[0].customer_id;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    TestName: 'Set null in some keys We need to write this test case in PUT and REPLACE file This is important please implement',
                },
                {
                    TestName: 'prehook, posthook (14-15)',
                },
                {
                    No: 288,
                    Id: '14',
                    Docs: 'NA',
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
                    PostHook: `this.temp['common-14'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 289,
                    Id: '16',
                    Docs: 'Y',
                    TestName: 'Save Nested tables data',
                    Collection: 'cities',
                    Params: '/save-single-or-multiple',
                    Body: {
                        state_id: {
                            id: 980,
                            state_name: 'MP',
                            country_id: {
                                id: 456,
                                country_name: 'Nepal',
                            },
                        },
                        id: '501',
                        city_name: 'Indore',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.city_name).eql("Indore");
                        expect(resp.data.id).eql(501);
                        expect(resp.data.state_id).eql(980);
                    `,
                    // @formatter:on
                },
                {
                    No: 290,
                    Id: '17',
                    Docs: 'NA',
                    TestName: 'Get state by Id to check above test',
                    Collection: 'states',
                    Method: 'get',
                    Params: '/get-by-id/980',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.state_name).eql("MP");
                        expect(resp.data.id).eql(980);
                        expect(resp.data.country_id).eql(456);
                    `,
                    // @formatter:on
                },
                {
                    No: 292,
                    Id: '19',
                    Docs: 'NA',
                    TestName: 'Get country by Id to check above test',
                    Collection: 'countries',
                    Method: 'get',
                    Params: '/get-by-id/456',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.id).eql(456);
                        expect(resp.data.country_name).eql("NEPAL");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '16-17-18-19-20, for save Nested',
                },
                {
                    TestName: 'Headers test cases',
                },
                {
                    No: 294,
                    Id: '21',
                    TestName: 'Custom header added',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1004']();`,
                    // @formatter:on
                    Headers: {
                        bhavesh: 'custom header test',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(test.Headers.bhavesh).equals('custom header test');`,
                    // @formatter:on
                },
                {
                    No: 295,
                    Id: '22',
                    TestName: 'x-am-content-type-response',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1004']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body[0].phone = 84603524818;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain(['<?xml']);`,
                    // @formatter:on
                },
                {
                    No: 296,
                    Id: '23',
                    TestName: 'x-am-response-case',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1004']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body[0].phone = 84260352318;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if(tab.tabSettings.ins === "mongodb") {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'id', 'lastName', 'lastUpdate', 'phone',
                            'pincode');
                        } else {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'lastName', 'lastUpdate', 'phone','pincode','shippingId');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 297,
                    Id: '24',
                    TestName: 'x-am-response-object-type',
                    Params: '/save-single-or-multiple',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'pincode',
                                t_col: 'products',
                                t_key: 'price',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-response-object-type': 'make_flat',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.include({"pincode_name":"Mariam23","pincode_description":"iowe","pincode_image_url":"http://lorempixel.com/640/480/food","pincode_price":42187,"pincode_category_id":56572,"pincode_owner_id":3,"first_name":"Maida","last_name":"Lukas","phone":9893786534});`,
                    // @formatter:on
                },
                {
                    No: 298,
                    Id: '25',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 84603528788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.property('meta');`,
                    // @formatter:on
                },
                {
                    TestName: 'Get encrypted data (26-28)',
                },
                {
                    No: 299,
                    Id: '26',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body={"find":{"user":ST.g.adminUser._id,"active":true}}`,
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
                    No: 300,
                    Id: '27',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 846035438788;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql('Maida');
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 301,
                    Id: '28',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = 84603528456;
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
                    TestName: 'x-am-content-type-response (29-30)',
                },
                {
                    No: 302,
                    Id: '29',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 823443528788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain('first_name: Maida');`,
                    // @formatter:on
                },
                {
                    No: 303,
                    Id: '30',
                    TestName: 'x-am-content-type-response: application/octet-stream',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-content-type-response': 'application/octet-stream',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 923443528788;`,
                    // @formatter:on
                },
                {
                    No: 304,
                    Id: '31',
                    TestName: 'x-am-response-case using in deep',
                    Params: '/save-single-or-multiple',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'pincode',
                                t_col: 'products',
                                t_key: 'price',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 13443528788;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if(tab.tabSettings.ins === "mongodb") {
                            expect(resp.data).to.have.all.keys('customerId', 'firstName', 'id', 'lastName', 'lastUpdate', 'phone',
                             'pincode','shippingId');
                            expect(resp.data.pincode).to.have.any.keys('categoryId','ownerId');
                         } else {
                            expect(resp.data).to.have.all.keys('customerId', 'firstName', 'lastName', 'lastUpdate', 'phone','pincode','shippingId');
                         }
                    `,
                    // @formatter:on
                },
                {
                    No: 305,
                    Id: '32',
                    Docs: 'NA',
                    TestName: 'Save new orders data',
                    Collection: 'orders',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3023']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb" || tab.tabSettings.ins==="postgresql") {
                            body.id = 887;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.total).gte(50000);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp.nextBody;`,
                    // @formatter:on
                },
                {
                    TestName: 'Below 32 are for Ticket 93',
                },
                {
                    TestName: '35,36,37 is used to check nested level save and revert if there an error',
                },
                {
                    No: 306,
                    Id: '35',
                    Docs: 'Y',
                    TestName: 'Nested save failed and revert parent saved data',
                    Collection: 'cities',
                    Params: '/save-single-or-multiple',
                    Body: {
                        state_id: {
                            id: 800,
                            state_name: 'JARKHAND',
                            country_id: {
                                id: 987,
                                country_namee: 'Switzerland',
                            },
                        },
                        id: '901',
                        city_name: 'KALOL',
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].field).eql("country_namee");`,
                    // @formatter:on
                },
                {
                    No: 307,
                    Id: '36',
                    TestName: 'Check city is added or not for above',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `resp.data.forEach((res)=>{expect(res.city_name !== 'KALOL').true;});`,
                    // @formatter:on
                },
                {
                    No: 308,
                    Id: '37',
                    TestName: 'Check state is added or not for above',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `resp.data.forEach((res)=>{expect(res.city_name !== 'JARKHAND').true;});`,
                    // @formatter:on
                },
                {
                    No: 309,
                    Id: '38',
                    Docs: 'NA',
                    TestName: 'save data',
                    Collection: 'states',
                    Params: '/save-single-or-multiple',
                    Body: {
                        country_id: 302,
                        state_name: 'Ola',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `if (tab.tabSettings.ins==="mongodb" || tab.tabSettings.ins==="postgresql") { body.id = 888; }`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved-id'] = resp.data.id;`,
                    // @formatter:on
                },
                {
                    No: 310,
                    Id: '39',
                    Docs: 'NA',
                    TestName: 'Again save with above data and got error',
                    Collection: 'states',
                    Params: '/save-single-or-multiple',
                    Body: {
                        country_id: 302,
                        state_name: 'Ola',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `if (tab.tabSettings.ins==="mongodb" || tab.tabSettings.ins==="postgresql") { body.id = 888; }`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('uniqueCombination');
                        expect(resp.errors[0].message).eql("Please provide unique combination for keys ['state_name', 'country_id'] in data index '0'. It is violating 'SUPER_KEY' constrain 'state_name_country_id'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 6473,
                    Id: '39xxx',
                    Docs: 'NA',
                    TestName: 'try to save with multiple data',
                    Collection: 'states',
                    Params: '/master-save',
                    Body: [
                        {
                            country_id: 555,
                            state_name: 'Chetak',
                        },
                        {
                            country_id: 302,
                            state_name: 'Ola',
                        },
                    ],
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `if (tab.tabSettings.ins==="mongodb" || tab.tabSettings.ins==="postgresql") { body[0].id = 880; body[1].id = 889; }`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('uniqueCombination');
                        expect(resp.errors[0].message).eql("Please provide unique combination for keys ['state_name', 'country_id'] in data index '0'. It is violating 'SUPER_KEY' constrain 'state_name_country_id'.");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '38,39,40,41,42,43 uniqueCombination validation ticket 80',
                },
                {
                    No: 6474,
                    Id: '39xx',
                    Docs: 'NA',
                    TestName: 'Try to update with save data',
                    Collection: 'states',
                    Method: 'put',
                    Params: '/update-by-id/201/id',
                    Body: {
                        country_id: 302,
                        state_name: 'Ola',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('uniqueCombination');
                        expect(resp.errors[0].message).eql("Please provide unique combination for keys ['state_name', 'country_id'] in data index '0'. It is violating 'SUPER_KEY' constrain 'state_name_country_id'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 6475,
                    Id: '39x',
                    Docs: 'NA',
                    TestName: 'Try to update many API with save data',
                    Collection: 'states',
                    Method: 'put',
                    Params: '/update-many',
                    Body: {
                        find: {
                            id: 1024,
                        },
                        updateData: {
                            country_id: 302,
                            state_name: 'Ola',
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.id = this.temp['saved-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('uniqueCombination');
                        expect(resp.errors[0].message).eql("Please provide unique combination for keys ['state_name', 'country_id'] in data index '0'. It is violating 'SUPER_KEY' constrain 'state_name_country_id'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 311,
                    Id: '43',
                    Docs: 'NA',
                    TestName: 'Delete above added states',
                    Collection: 'states',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['saved-id'] + "/id";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.id).eql(this.temp['saved-id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved-id'];`,
                    // @formatter:on
                },
                {
                    TestName: '44 For ticket 525',
                },
                {
                    No: 312,
                    Id: '44',
                    TestName: 'Get all auto increment list',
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
                },
                {
                    No: 313,
                    Id: '101',
                    TestName: 'Delete extra data from customers table',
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
                        expect(resp.data.deletedRowsCount).gt(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 314,
                    Id: '102',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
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
                {
                    No: 315,
                    Id: '103',
                    TestName: 'Delete extra data from cities table',
                    Collection: 'cities',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            id: {
                                $gt: 123,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRowsCount).gt(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 316,
                    Id: '104',
                    TestName: 'Get all cities to test above test',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                resp.data.forEach((ele)=>{
                                    expect(ele.id).not.to.be.gt(123);
                                });
                                expect(resp.data.length).eql(23);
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
                    No: 317,
                    Id: '1',
                    TestName: 'Get without token and get error',
                    Params: '/save-single-or-multiple',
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
                    No: 318,
                    Id: '2',
                    TestName: 'Get with null token and get error',
                    Params: '/save-single-or-multiple',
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
                    No: 319,
                    Id: '3',
                    TestName: 'Try to save with unknown key',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_namee: 'Kyra11',
                        last_name: 'Vivienne',
                        phone: '9405405047',
                        last_update: '2021-06-06T01:49:43.336Z',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors.length).eql(3);

                    `,
                    // @formatter:on
                },
                {
                    No: 320,
                    Id: '4',
                    TestName: 'Try to save with unknown key in multiple',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1006']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 4,
                },
                {
                    No: 321,
                    Id: '5',
                    TestName: 'Do not send required fields',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 4,
                },
                {
                    No: 322,
                    Id: '6',
                    TestName: 'Send invalid data-type value',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'Deewvin',
                        last_name: 'Danwwdre',
                        phone: 'werwerwe',
                        pincode: 787878,
                        shipping_id: 8,
                        last_update: '2021-06-06T15:00:22.875Z',
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 2,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[1].type).eql("invalidValue");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[1].code).eql(400);
                        expect(resp.errors[0].field).eql("phone");
                        expect(resp.errors[1].field).eql("phone");
                        expect(resp.errors[0].message).eql("'werwerwe' is not a valid number for key 'phone'.");
                        expect(resp.errors[1].message).eql("Invalid number in 'phone' field.");
                    `,
                    // @formatter:on
                },
                {
                    No: 323,
                    Id: '7',
                    TestName: 'Save without body',
                    Params: '/save-single-or-multiple',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let fields = ['first_name', 'last_name', 'phone', 'last_update', 'pincode', 'shipping_id'];
                        resp.errors.forEach((res)=>{
                            expect(res.type).equals('required');
                            expect(res.field).to.be.oneOf(fields);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 324,
                    Id: '8',
                    TestName: 'save with primary key 501',
                    Params: '/save-single-or-multiple',
                    Body: {
                        customer_id: 501,
                        first_name: 'Deewvin',
                        last_name: 'Danwwdre',
                        phone: 9897234456,
                        pincode: 787878,
                        shipping_id: 8,
                        last_update: '2021-06-06T15:00:22.875Z',
                    },
                    StatusCode: 201,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['old_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 325,
                    Id: '9',
                    TestName: 'Save with same primary key 501',
                    Params: '/save-single-or-multiple',
                    Body: {
                        customer_id: 501,
                        first_name: 'Deewvin',
                        last_name: 'Danwwdre',
                        phone: 897867456,
                        pincode: 787878,
                        shipping_id: 8,
                        last_update: '2021-06-06T15:00:22.875Z',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            body._id = this.temp['old_id'];
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "mongodb") {
                           expect(resp.errors[0].message).contain('duplicate having value');
                        } else if(tab.tabSettings.ins === "mariadb") {
                           expect(resp.errors[0].message).contain("Duplicate entry '501' for key 'PRIMARY'");
                        } else if(tab.tabSettings.ins === "postgresql") {
                           expect(resp.errors[0].message).contain('duplicate key value violates unique constraint "customers_pkey"');
                        } else if(tab.tabSettings.ins === "mysql_8") {
                           expect(resp.errors[0].message).contain("Duplicate entry '501' for key 'customers.PRIMARY'");
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['old_id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'Save with duplicate primary key (8-9)',
                },
                {
                    No: 326,
                    Id: '10',
                    TestName: 'Multiple objects with some missing keys',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1007']();`,
                    // @formatter:on
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Please provide valid 'first_name' field with type 'string'.");`,
                    // @formatter:on
                },
                {
                    No: 327,
                    Id: '11',
                    TestName: 'Multiple errors in single save',
                    Collection: 'products',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1008']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).equal('created_att');
                        expect(resp.errors[1].field).equal('descriptioen');
                        expect(resp.errors[0].message).contain('Property not found in schema for key');
                        expect(resp.errors[1].message).contain('Property not found in schema for key');
                    `,
                    // @formatter:on
                },
                {
                    No: 328,
                    Id: '12',
                    TestName: 'Check maxLength validation',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1009']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('maxLength');
                        expect(resp.errors[0].field).eql('first_name');
                        expect(resp.errors[0].message).contain('should have maximum length of');
                    `,
                    // @formatter:on
                },
                {
                    No: 329,
                    Id: '13',
                    TestName: 'SAVE in customer_products, do not give body. The customer_products table doest not have any require field, in that case we set error message. We created this table in mysql and mariadb so we expect accordingly.',
                    Collection: 'customer_products',
                    Params: '/save-single-or-multiple',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "mysql_8" || tab.tabSettings.ins === "mariadb") {
                            expect(resp.errors[0].message).eql('Please provide request body.');
                        } else {
                            expect(resp.errors[0].message).contain("Schema is not defined for this collection");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 330,
                    Id: '101',
                    TestName: 'Delete extra data from customers table',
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
                        expect(resp.data.deletedRowsCount).gt(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 331,
                    Id: '102',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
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
                method: 'post',
            },
            tests: [
                {
                    TestName: '1,2,3 uniqueCombination validation ticket 80',
                },
                {
                    No: 332,
                    Id: '1',
                    TestName: 'save data',
                    Collection: 'states',
                    Params: '/save-single-or-multiple',
                    Body: {
                        country_id: 302,
                        state_name: 'Ola',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = 888;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved-id'] = resp.data.id;`,
                    // @formatter:on
                },
                {
                    No: 333,
                    Id: '2',
                    TestName: 'Replace by id with same data',
                    Collection: 'states',
                    Method: 'put',
                    Params: '/replace-by-id/201/id',
                    Body: {
                        country_id: 302,
                        state_name: 'Ola',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = 888;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('uniqueCombination');
                        expect(resp.errors[0].message).eql("Please provide unique combination for keys ['state_name', 'country_id'] in data index '0'. It is violating 'SUPER_KEY' constrain 'state_name_country_id'.");
                    `,
                    // @formatter:on
                },
                {
                    No: 334,
                    Id: '3',
                    TestName: 'Delete above added states',
                    Collection: 'states',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/" + this.temp['saved-id'] + "/id";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.id).eql(this.temp['saved-id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['saved-id'];`,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 461',
                },
                {
                    No: 335,
                    Id: '4',
                    TestName: 'Try to save invalid values in array',
                    Collection: 'array_operation_tests',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4058']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("ages");
                        expect(resp.errors[0].message).eql("Please provide valid value in ages.");
                        expect(resp.errors[0].code).eql(400);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            // Rows of their own, with ids of their own, in a table nothing counts by id : an identity column never goes back,
            // and the customers of the other tabs are found by theirs.
            id: 'RETURN_DATA',
            tabSettings: {
                col: 'branches',
                method: 'post',
            },
            tests: [
                {
                    No: 6565,
                    Id: '1',
                    TestName: 'returnData=false : a save answers how many rows it saved',
                    Params: '/save-single-or-multiple?returnData=false',
                    Body: [
                        { id: 9001, name: 'RD_SAVE' },
                        { id: 9002, name: 'RD_SAVE' },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.have.all.keys('savedRowsCount');
                        expect(resp.data.savedRowsCount).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 6566,
                    Id: '2',
                    TestName: 'returnData=false : one row saved, its number',
                    Params: '/save-single-or-multiple?returnData=false',
                    Body: { id: 9003, name: 'RD_SAVE' },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ savedRowsCount: 1 });`,
                    // @formatter:on
                },
                {
                    No: 6567,
                    Id: '3',
                    TestName: 'returnData=true : the saved row, as it is by default',
                    Params: '/save-single-or-multiple?returnData=true',
                    Body: { id: 9004, name: 'RD_SAVE' },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).equals('RD_SAVE');`,
                    // @formatter:on
                },
                {
                    No: 6568,
                    Id: '4',
                    TestName: 'The saved rows are there, and go',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_SAVE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deletedRowsCount: 4 });`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
