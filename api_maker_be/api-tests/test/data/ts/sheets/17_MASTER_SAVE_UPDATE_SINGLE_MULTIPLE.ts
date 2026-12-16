import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'MASTER SAVE UPDATE SINGLE MULTIPLE',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
        col: 'customers',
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
                    No: 878,
                    Id: '1',
                    Doc: 'NA',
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
                    PostHook: `
                        this.temp.nextBody = resp.data;
                        this.temp.nextBody.customer_id = 511;
                    `,
                    // @formatter:on
                },
                {
                    No: 879,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Save',
                    Method: 'post',
                    Params: '/master-save',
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
                    PostHook: `
                        this.temp.response_customer_id = resp.data.customer_id
                        delete this.temp.nextBody;
                    `,
                    // @formatter:on
                },
                {
                    No: 880,
                    Id: '3',
                    Doc: 'NA',
                    TestName: 'Get Saved Row',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: ` finalUrl = finalUrl + "?customer_id=" + this.temp.response_customer_id;`,
                    // @formatter:on
                },
                {
                    No: 881,
                    Id: '4',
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
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.customer_id = this.temp.response_customer_id;`,
                    // @formatter:on
                },
                {
                    No: 882,
                    Id: '5',
                    Doc: 'NA',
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
                    No: 883,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'Bulk Insert multiple records',
                    Method: 'post',
                    Params: '/master-save',
                    Body: [
                        {
                            first_name: 'JAMES',
                            last_name: 'BOND',
                            phone: 654654654,
                            pincode: 989898,
                            shipping_id: 2,
                            last_update: '2006-02-15T04:34:00.000Z',
                        },
                        {
                            first_name: 'JAMES2',
                            last_name: 'BOND2',
                            phone: 987897897,
                            pincode: 989898,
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

                        expect(resp.data[0].first_name).equals('JAMES');
                        expect(resp.data[1].first_name).equals('JAMES2');

                        expect(resp.data[0].last_update.indexOf('2006-02-15')).gte(0);
                        expect(resp.data[1].last_update.indexOf('2006-02-14')).gte(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 884,
                    Id: '7',
                    Doc: 'NA',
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
                        body.rowsCount = 2;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        this.temp.nextBody = resp.data;
                        this.temp.nextBody[0].customer_id = 811;
                        this.temp.nextBody[1].customer_id = 812;
                    `,
                    // @formatter:on
                },
                {
                    No: 885,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Save Multiple with select few columns in response',
                    Method: 'post',
                    Params: '/master-save',
                    QueryParams: {
                        select: 'first_name, customer_id',
                    },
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
                        resp.data.forEach((res) => {
                            expect(res).to.not.have.property('pincode');
                            expect(res).to.not.have.property('phone');
                            expect(res).to.not.have.property('shipping_id');
                            expect(res).to.not.have.property('last_update');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 886,
                    Id: '9',
                    Doc: 'Y',
                    TestName: 'Save Multiple with primary autogenerate key',
                    Method: 'post',
                    Params: '/master-save',
                    Body: [
                        {
                            customer_id: 7958,
                            first_name: 'June',
                            last_name: 'Sage',
                            phone: '9246360323',
                            pincode: 789456,
                            shipping_id: 2,
                            last_update: '2021-06-14T16:39:01.857Z',
                        },
                        {
                            customer_id: 7959,
                            first_name: 'Vincent',
                            last_name: 'Damian',
                            phone: '9390985594',
                            pincode: 789456,
                            shipping_id: 2,
                            last_update: '2021-06-14T13:06:05.930Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 887,
                    Id: '10',
                    Doc: 'Y',
                    TestName: 'Save Multiple, in that payload one object has primary_key and another has no primary_key',
                    Method: 'post',
                    Params: '/master-save',
                    Body: [
                        {
                            customer_id: 8946,
                            first_name: 'Rafael',
                            last_name: 'Janiya',
                            phone: '9864791846',
                            pincode: 789456,
                            shipping_id: 2,
                            last_update: '2021-06-14T11:38:37.478Z',
                        },
                        {
                            first_name: 'Tiana',
                            last_name: 'Lysanne',
                            phone: '9492300252',
                            pincode: 789456,
                            shipping_id: 2,
                            last_update: '2021-06-15T03:58:50.683Z',
                        },
                    ],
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
                    No: 888,
                    Id: '14',
                    Doc: 'NA',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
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
                    PostHook: `this.temp['common-14'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 889,
                    Id: '16',
                    Doc: 'Y',
                    TestName: 'Save Nested tables data',
                    Collection: 'cities',
                    Params: '/master-save',
                    Body: {
                        state_id: {
                            id: 981,
                            state_name: 'MPP',
                            country_id: {
                                id: 456,
                                country_name: 'Nepal',
                            },
                        },
                        id: '501',
                        city_name: 'Indore',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl + "?deep=state_id,+state_id.country_id";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.id).eql(501);
                        expect(resp.data.city_name).eql('Indore');
                        expect(resp.data.state_id.id).eql(981);
                        expect(resp.data.state_id.state_name).eql('MPP');
                        expect(resp.data.state_id.country_id.id).eql(456);
                        expect(resp.data.state_id.country_id.country_name).eql('NEPAL');
                    `,
                    // @formatter:on
                },
                {
                    No: 890,
                    Id: '17',
                    Doc: 'NA',
                    TestName: 'Get state by Id to check above test',
                    Collection: 'states',
                    Method: 'get',
                    Params: '/get-by-id/981',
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
                        expect(resp.data.state_name).eql("MPP");
                        expect(resp.data.id).eql(981);
                        expect(resp.data.country_id).eql(456);
                    `,
                    // @formatter:on
                },
                {
                    No: 892,
                    Id: '19',
                    Doc: 'NA',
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
                    No: 894,
                    Id: '21',
                    TestName: 'Custom header added',
                    Params: '/master-save',
                    Body: [
                        {
                            first_name: 'Weldon',
                            last_name: 'Hudson',
                            last_update: '2021-09-09T10:02:33.525Z',
                            phone: 230589532,
                            pincode: 342533,
                        },
                    ],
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
                    No: 895,
                    Id: '22',
                    TestName: 'x-am-content-type-response',
                    Params: '/master-save',
                    Body: [
                        {
                            first_name: 'Weldon',
                            last_name: 'Hudson',
                            last_update: '2021-09-09T10:02:33.525Z',
                            phone: 6230589532,
                            pincode: 342533,
                        },
                    ],
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain(['<?xml']);`,
                    // @formatter:on
                },
                {
                    No: 896,
                    Id: '23',
                    TestName: 'x-am-response-case',
                    Params: '/master-save',
                    Body: [
                        {
                            first_name: 'Weldon',
                            last_name: 'Hudson',
                            last_update: '2021-09-09T10:02:33.525Z',
                            phone: 7230589532,
                            pincode: 342533,
                        },
                    ],
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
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
                    No: 897,
                    Id: '24',
                    TestName: 'x-am-response-object-type',
                    Params: '/master-save',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'pincode',
                                t_col: 'products',
                                t_key: 'price',
                            },
                        ],
                    },
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '998193786534',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-response-object-type': 'make_flat',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.any.keys('pincode_image_url','pincode_category_id','pincode_owner_id');`,
                    // @formatter:on
                },
                {
                    No: 898,
                    Id: '25',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    Params: '/master-save',
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '29893786534',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.property('meta');`,
                    // @formatter:on
                },
                {
                    TestName: 'Get encrypted data (26-28)',
                },
                {
                    No: 899,
                    Id: '26',
                    Doc: 'NA',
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
                    No: 900,
                    Id: '27',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    Params: '/master-save',
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '9803786534',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql('Maida');
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 901,
                    Id: '28',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    Params: '/master-save',
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '900000004',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    StatusCode: 201,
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
                    TestName: 'x-am-content-type-response (29-30)',
                },
                {
                    No: 902,
                    Id: '29',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/master-save',
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '60000005',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain('first_name: Maida');`,
                    // @formatter:on
                },
                {
                    No: 903,
                    Id: '30',
                    TestName: 'x-am-content-type-response: application/octet-stream',
                    Params: '/master-save',
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '8000005055',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-content-type-response': 'application/octet-stream',
                    },
                },
                {
                    No: 904,
                    Id: '31',
                    TestName: 'x-am-response-case using in deep',
                    Params: '/master-save',
                    QueryParams: {
                        deep: [
                            {
                                s_key: 'pincode',
                                t_col: 'products',
                                t_key: 'price',
                            },
                        ],
                    },
                    Body: {
                        first_name: 'Maida',
                        last_name: 'Lukas',
                        phone: '352100000',
                        last_update: '2021-09-10T03:33:24.353Z',
                        pincode: 42187,
                        shipping_id: 94651,
                    },
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 201,
                    Success: true,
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
                    TestName: '32 to 42 for update Nested',
                },
                {
                    No: 905,
                    Id: '32',
                    Doc: 'NA',
                    TestName: 'get all cities',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        if (tab.tabSettings.ins==="mongodb") {
                        for (let item of resp.data) {
                            if (item.id === 102) this.temp['city_102_id'] = item._id;
                        }}
                    `,
                    // @formatter:on
                },
                {
                    No: 906,
                    Id: '33',
                    Doc: 'NA',
                    TestName: 'get all states',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        if (tab.tabSettings.ins==="mongodb") {
                        for (let item of resp.data) {
                            if (item.id === 201) this.temp['state_201_id'] = item._id;
                        }}
                    `,
                    // @formatter:on
                },
                {
                    No: 907,
                    Id: '34',
                    Doc: 'NA',
                    TestName: 'get all countries',
                    Collection: 'countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        if (tab.tabSettings.ins==="mongodb") {
                        for (let item of resp.data) {
                            if (item.id === 301) this.temp['country_301_id'] = item._id;
                        }}
                    `,
                    // @formatter:on
                },
                {
                    No: 908,
                    Id: '35',
                    Doc: 'Y',
                    TestName: 'Update Nested data',
                    Collection: 'cities',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4031']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {
                            body._id = this.temp['city_102_id'];
                            body.state_id._id = this.temp['state_201_id'];
                            body.state_id.country_id._id = this.temp['country_301_id'];
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.city_name).eql("RAJKOT-2");`,
                    // @formatter:on
                },
                {
                    No: 909,
                    Id: '36',
                    Doc: 'NA',
                    TestName: 'get all cities',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 102) expect(item.city_name).eql("RAJKOT-2");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 910,
                    Id: '37',
                    Doc: 'NA',
                    TestName: 'get all states',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 201) expect(item.state_name).eql("GUJARAT-2");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 911,
                    Id: '38',
                    Doc: 'NA',
                    TestName: 'get all countries',
                    Collection: 'countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 301) expect(item.country_name).eql("INDIA-2");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 912,
                    Id: '39',
                    Doc: 'Y',
                    TestName: 'Revert above Update Nested data changes',
                    Collection: 'cities',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4032']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {
                            body._id = this.temp['city_102_id'];
                            body.state_id._id = this.temp['state_201_id'];
                            body.state_id.country_id._id = this.temp['country_301_id'];
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.city_name).eql("RAJKOT");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['city_102_id'];
                        delete this.temp['state_201_id'];
                        delete this.temp['country_301_id'];
                    `,
                    // @formatter:on
                },
                {
                    No: 913,
                    Id: '40',
                    Doc: 'NA',
                    TestName: 'get all cities',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 102) expect(item.city_name).eql("RAJKOT");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 914,
                    Id: '41',
                    Doc: 'NA',
                    TestName: 'get all states',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 201) expect(item.state_name).eql("GUJARAT");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 915,
                    Id: '42',
                    Doc: 'NA',
                    TestName: 'get all countries',
                    Collection: 'countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.id === 301) expect(item.country_name).eql("INDIA");
                        }
                    `,
                    // @formatter:on
                },
                {
                    TestName: '43 to 52 for ticket 701',
                },
                {
                    No: 916,
                    Id: '43',
                    TestName: 'Get all data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['getData'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 917,
                    Id: '44',
                    TestName: 'Save and update at two different object at same time. Check the updated object data only update the given field value and all other field value should be same. Here while in update object we do not provide the require fields yet it will update the data.',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7041']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            body[1]._id = this.temp['getData']._id;
                        } else {body[1].customer_id = this.temp['getData'].customer_id;}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first_name).eql('Caden');
                        expect(resp.data[1].first_name).eql('Norval');
                        expect(resp.data[1].last_name).eql(this.temp['getData'].last_name);
                        expect(resp.data[1].pincode).eql(this.temp['getData'].pincode);
                        expect(resp.data[1].shipping_id).eql(this.temp['getData'].shipping_id);
                        expect(resp.data[1].phone).eql(this.temp['getData'].phone);
                        expect(resp.data[1].customer_id).eql(this.temp['getData'].customer_id);
                    `,
                    // @formatter:on
                },
                {
                    No: 918,
                    Id: '45',
                    TestName: 'Revert above added data',
                    Method: 'delete',
                    Params: '/Caden/first_name',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.last_name).eql('Beau');`,
                    // @formatter:on
                },
                {
                    No: 919,
                    Id: '46',
                    TestName: 'Revert above Updated data',
                    Method: 'put',
                    Params: '/update-by-id/$id/customer_id',
                    Body: {
                        first_name: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl.replace('$id',this.temp['getData'].customer_id);
                        body.first_name = this.temp['getData'].first_name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.last_name).eql(this.temp['getData'].last_name);
                        expect(resp.data.pincode).eql(this.temp['getData'].pincode);
                        expect(resp.data.shipping_id).eql(this.temp['getData'].shipping_id);
                        expect(resp.data.phone).eql(this.temp['getData'].phone);
                        expect(resp.data.customer_id).eql(this.temp['getData'].customer_id);
                        expect(resp.data.first_name).eql(this.temp['getData'].first_name);
                    `,
                    // @formatter:on
                },
                {
                    No: 920,
                    Id: '47',
                    TestName: 'Try to Save Nested country->state->city but here if we provide country data wrong it will give error and also remove the saved state and city',
                    Collection: 'cities',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7042']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("city_name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("You can not save city_name as 'ABROAD'");
                    `,
                    // @formatter:on
                },
                {
                    No: 921,
                    Id: '48',
                    TestName: 'Check the above state data is remove or not',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.state_name==='LOO')).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 922,
                    Id: '49',
                    TestName: 'Check the above countries data is remove or not',
                    Collection: 'countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.country_name==='Malaysia')).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 923,
                    Id: '50',
                    TestName: 'Try to Save & Update at same time. Here we update country_name and save Nested country->state->city but here if we provide city data wrong it will give error and also remove the saved state and updated country data.',
                    Collection: 'cities',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7043']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("city_name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].message).eql("You can not save city_name as 'ABROAD'");
                    `,
                    // @formatter:on
                },
                {
                    No: 924,
                    Id: '51',
                    TestName: 'Check the above state data is remove or not',
                    Collection: 'states',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.state_name==='LOO')).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 925,
                    Id: '52',
                    TestName: 'Check the above updated Country data is changed or not',
                    Collection: 'countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.id=== 301)).country_name).eql('INDIA');`,
                    // @formatter:on
                },
                {
                    No: 926,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Delete extra data from customers table',
                    Method: 'post',
                    Params: '/query/delete',
                    // A first name made by chance in an earlier test can be one of the names kept (MariaDB compares them case
                    // blind) : the rows after the ones of the test data go by their id too, the limit test 102 checks.
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.find = { $or: [body.find, { customer_id: { $gt: 10 } }] };
                    `,
                    // @formatter:on
                    Body: {
                        find: {
                            first_name: {
                                $nin: [
                                    'PENELOPE',
                                    'NICK',
                                    'ED',
                                    'JENNIFER',
                                    'JOHNNY',
                                    'GRACE',
                                    'MATTHEW',
                                    'JOE',
                                    'CHRISTIAN',
                                ],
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
                    No: 927,
                    Id: '102',
                    Doc: 'Na',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(10);
                        resp.data.forEach((ele)=>{
                            expect(ele.customer_id).not.to.be.gt(10);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 928,
                    Id: '103',
                    Doc: 'Na',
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
                    No: 929,
                    Id: '104',
                    Doc: 'NA',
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
                    No: 930,
                    Id: '1',
                    TestName: 'Get without token and get error',
                    Params: '/master-save',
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
                    No: 931,
                    Id: '2',
                    TestName: 'Get with null token and get error',
                    Params: '/master-save',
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
                    No: 932,
                    Id: '3',
                    TestName: 'Try to save with unknown key',
                    Params: '/master-save',
                    Body: {
                        first_namee: 'Kyra11',
                        last_name: 'Vivienne',
                        phone: '9405405047',
                        last_update: '2021-06-06T01:49:43.336Z',
                    },
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 3,
                },
                {
                    No: 933,
                    Id: '4',
                    TestName: 'Try to save with unknown key in multiple',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1025']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    ErrorsCount: 4,
                },
                {
                    No: 934,
                    Id: '5',
                    TestName: 'Do not send required fields Its giving different error count in MongoDB and MySql',
                    Params: '/master-save',
                    Body: {
                        first_name: 'bhavesh',
                    },
                    StatusCode: 400,
                    Success: false,
                },
                {
                    No: 935,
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
                    No: 936,
                    Id: '7',
                    TestName: 'Save without body',
                    Params: '/master-save',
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
                    No: 937,
                    Id: '8',
                    TestName: 'save with primary key 501',
                    Params: '/master-save',
                    Body: {
                        customer_id: 501,
                        first_name: 'Deewvin',
                        last_name: 'Danwwdre',
                        phone: 89745600,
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
                    No: 938,
                    Id: '9',
                    TestName: 'Save with same primary key 501, it will update',
                    Params: '/master-save',
                    Body: {
                        customer_id: 501,
                        first_name: 'Bhavesh',
                        last_name: 'Kadiya',
                        phone: 897456000,
                        pincode: 787878,
                        shipping_id: 8,
                        last_update: '2021-06-06T15:00:22.875Z',
                    },
                    StatusCode: 201,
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
                        expect(resp.data.first_name).eql('Bhavesh');
                        expect(resp.data.last_name).eql('Kadiya');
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
                    No: 939,
                    Id: '10',
                    TestName: 'Multiple objects with some missing keys',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1026']();`,
                    // @formatter:on
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Please provide valid 'first_name' field with type 'string'.");`,
                    // @formatter:on
                },
                {
                    No: 940,
                    Id: '101',
                    TestName: 'Delete extra data from customers table',
                    Method: 'post',
                    Params: '/query/delete',
                    // A first name made by chance in an earlier test can be one of the names kept (MariaDB compares them case
                    // blind) : the rows after the ones of the test data go by their id too, the limit test 102 checks.
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.find = { $or: [body.find, { customer_id: { $gt: 10 } }] };
                    `,
                    // @formatter:on
                    Body: {
                        find: {
                            first_name: {
                                $nin: [
                                    'PENELOPE',
                                    'NICK',
                                    'ED',
                                    'JENNIFER',
                                    'JOHNNY',
                                    'GRACE',
                                    'MATTHEW',
                                    'JOE',
                                    'CHRISTIAN',
                                ],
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
                    No: 941,
                    Id: '102',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(10);
                        resp.data.forEach((ele)=>{
                                expect(ele.customer_id).not.to.be.gt(10);
                            });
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
                    TestName: '1,2 for ticket 641',
                },
                {
                    No: 942,
                    Id: '1',
                    TestName: 'Try to save unknown field which is not in the schema using GEN > Master save',
                    Params: '/master-save',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7002']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl.replace("schema","gen");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.anotherField).eql('Dev');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['43_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 943,
                    Id: '2',
                    TestName: 'Delete above added data',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl + '/' + this.temp['43_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['43_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['43_id'];`,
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
                    No: 6578,
                    Id: '1',
                    TestName: 'returnData=false : a master save answers how many rows it saved',
                    Params: '/master-save?returnData=false',
                    Body: [
                        { id: 9031, name: 'RD_MASTER' },
                        { id: 9032, name: 'RD_MASTER' },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ savedRowsCount: 2 });`,
                    // @formatter:on
                },
                {
                    No: 6579,
                    Id: '2',
                    TestName: 'By default the saved row',
                    Params: '/master-save',
                    Body: { id: 9033, name: 'RD_MASTER' },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).equals('RD_MASTER');`,
                    // @formatter:on
                },
                {
                    No: 6580,
                    Id: '3',
                    TestName: 'The saved rows go',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_MASTER',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deletedRowsCount: 3 });`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
