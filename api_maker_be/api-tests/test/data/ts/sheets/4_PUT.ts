import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'PUT',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'put',
            },
            tests: [
                {
                    No: 336,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Update by id with select fields in return',
                    Params: '/update-by-id/1/',
                    QueryParams: {
                        select: 'first_name',
                    },
                    Body: {
                        first_name: 'TTTT',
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
                    Validate: `
                        expect(resp.data.first_name).equals('TTTT');
                        expect(Object.keys(resp.data).length).equals(2);

                    `,
                    // @formatter:on
                },
                {
                    No: 337,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Update all fields',
                    Params: '/update-by-id/1/',
                    Body: {
                        first_name: 'Jaylen',
                        last_name: 'Nayeli',
                        phone: 9679118705,
                        last_update: '2021-07-13T01:27:03.215Z',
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
                    Validate: `
                        expect(resp.data.customer_id).equals(1);
                        expect(resp.data.first_name).equals('Jaylen');
                        expect(resp.data.last_name).equals('Nayeli');
                        expect(resp.data.phone).equals(9679118705);

                    `,
                    // @formatter:on
                },
                {
                    No: 338,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Update with custom primary key',
                    Collection: 'products',
                    Params: '/update-by-id/1/owner_id',
                    Body: {
                        name: 'Damian',
                        status: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).equals("Damian");
                        if (tab.tabSettings.ins === "mongodb") {
                        expect(resp.data.status).true;
                        } else {
                        expect(resp.data.status).equals(1);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 339,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Upsert:true will save if not found',
                    Params: '/update-by-id/12/customer_id',
                    QueryParamsStr: 'upsert=true',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1010']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.customer_id).equals(12);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Get encrypted data (38-40)',
                },
                {
                    No: 340,
                    Id: '5',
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
                            if (item.name === "S3 Service") this.temp['put-38-id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 341,
                    Id: '6',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    Params: '/update-by-id/1/customer_id',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1010']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = '486315852';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.customer_id).eql(1);
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 342,
                    Id: '7',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    Params: '/update-by-id/1/customer_id',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1010']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.phone = '48631585234';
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
                    PostHook: `delete this.temp['put-38-id'];`,
                    // @formatter:on
                },
                {
                    No: 343,
                    Id: '7A',
                    Doc: 'Y',
                    TestName: 'Use primary key and update same filed which is provided in the primarykey',
                    Collection: 'products',
                    Params: '/update-by-id/Nicklaus/name',
                    Body: {
                        name: 'KADIYA',
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 344,
                    Id: '7B',
                    Doc: 'NA',
                    TestName: 'Test above update',
                    Collection: 'products',
                    Method: 'get',
                    Params: '/get-by-id/KADIYA/name',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('KADIYA');`,
                    // @formatter:on
                },
                {
                    No: 345,
                    Id: '7C',
                    Doc: 'NA',
                    TestName: 'Revert above changes',
                    Collection: 'products',
                    Params: '/update-by-id/KADIYA/name',
                    Body: {
                        name: 'Nicklaus',
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 6476,
                    Id: '7Cxx',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/update-by-id/12/customer_id',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1005']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain('first_name: Maida');`,
                    // @formatter:on
                },
                {
                    No: 6477,
                    Id: '7Cx',
                    TestName: 'x-am-response-case using in deep',
                    Params: '/update-by-id/12/customer_id',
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
                    // @formatter:off
                    // language=JavaScript
                    Validate: `if(tab.tabSettings.ins==="mongodb"){expect(resp.data).to.have.all.keys('customerId','firstName','id','lastName','lastUpdate','phone','pincode','shippingId');expect(resp.data.pincode).to.have.any.keys('categoryId','ownerId');}else{expect(resp.data).to.have.all.keys('customerId','firstName','lastName','lastUpdate','phone','pincode','shippingId');}`,
                    // @formatter:on
                },
                {
                    TestName: 'x-am-content-type-response',
                },
                {
                    TestName: 'Test case 8,9 for Ticket 81',
                },
                {
                    No: 346,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Try to update instance name',
                    Url: '/sites/instances/$instance_id',
                    Method: 'PUT',
                    Body: {
                        _id: '',
                        name: 'tt8956',
                    },
                    StatusCode: 200,
                    Success: 'ture',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instance_id', this.getInstanceIdForTestCase(tab,sheetSettings));
                        body._id = this.getInstanceIdForTestCase(tab,sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['inst'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 347,
                    Id: '9',
                    Doc: 'NA',
                    TestName: 'Get instances to check name',
                    Url: '/sites/instances/query',
                    Method: 'POST',
                    Body: {
                        find: {
                            user: '5d1b71821198582538bd1986',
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
                    Success: 'ture',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=> o._id===this.temp['inst']._id)).name).eql('tt8956');`,
                    // @formatter:on
                },
                {
                    No: 348,
                    Id: '10',
                    Doc: 'NA',
                    TestName: 'Revert above update instance name',
                    Url: '/sites/instances/$instance_id',
                    Method: 'PUT',
                    Body: {
                        _id: '',
                        name: 'mongodb',
                    },
                    StatusCode: 200,
                    Success: 'ture',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instance_id', this.getInstanceIdForTestCase(tab,sheetSettings));
                        body._id = this.getInstanceIdForTestCase(tab,sheetSettings);
                        if (this.temp['inst'].type === 'MONGO_DB') body.name = 'mongodb';
                        else if (this.temp['inst'].type === 'MYSQL_DB') body.name = 'mysql_8';
                        else if (this.temp['inst'].type === 'MARIA_DB') body.name = 'mariadb';
                        else if (this.temp['inst'].type === 'POSTGRE_SQL_DB') body.name = 'postgresql';
                    `,
                    // @formatter:on
                },
                {
                    No: 349,
                    Id: '11',
                    Doc: 'NA',
                    TestName: 'Get instances to check name',
                    Url: '/sites/instances/query',
                    Method: 'POST',
                    Body: {
                        find: {
                            user: '5d1b71821198582538bd1986',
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
                    Success: 'ture',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.type === "MONGO_DB") {expect(re.name).eql('mongodb');}
                            else if (re.type === "MYSQL_DB") {expect(re.name).contain('mysql');}
                            else if (re.type === "MARIA_DB") {expect(re.name).eql('mariadb');}
                            else if (re.type === "POSTGRE_SQL_DB") {expect(re.name).eql('postgresql');}
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 350,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'revert updation of customer_id-1',
                    Method: 'put',
                    Params: '/update-by-id/1/',
                    Body: {
                        first_name: 'PENELOPE',
                        last_name: 'GUINESS',
                        phone: 123456789,
                        last_update: '2006-02-15 04:34:33',
                        pincode: 100050,
                        shipping_id: 1,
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
                },
                {
                    No: 351,
                    Id: '102',
                    Doc: 'NA',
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
                },
                {
                    No: 352,
                    Id: '103',
                    Doc: 'NA',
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
                    No: 353,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'revert updation of products table',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/1/owner_id',
                    Body: {
                        name: 'Mariam66',
                        status: 0,
                    },
                    StatusCode: 200,
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'put',
                ins: 'mongodb',
            },
            tests: [
                {
                    No: 354,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Update by id with select',
                    Params: '/update-by-id/60ae24c8c37cd955cc144162',
                    QueryParams: {
                        select: 'first_name',
                    },
                    Body: {
                        first_name: 'TTTT',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('TTTT');
                        expect(Object.keys(resp.data).length).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 355,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Upsert:true will save if not found',
                    Params: '/update-by-id/12/customer_id',
                    QueryParamsStr: 'upsert=true',
                    Body: {
                        first_name: 'Guadalupe',
                        last_name: 'Angelica',
                        last_update: '2021-07-24T23:30:03.483Z',
                        phone: '9731715877',
                        pincode: 382450,
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customer_id).equals(12);`,
                    // @formatter:on
                },
                {
                    No: 356,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Revert updation',
                    Collection: 'customers',
                    Method: 'put',
                    Params: '/update-by-id/60ae24c8c37cd955cc144162',
                    Body: {
                        first_name: 'PENELOPE',
                    },
                    StatusCode: 200,
                },
                {
                    No: 357,
                    Id: '102',
                    Doc: 'NA',
                    TestName: 'Delete extra data from customers table',
                    Collection: 'customers',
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
                    No: 358,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Get all customers to test above test',
                    Collection: 'customers',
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
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'put',
            },
            tests: [
                {
                    No: 359,
                    Id: '1',
                    TestName: 'update-by-id\' not given',
                    Body: {
                        first_name: 'Jovan1',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Method not allowed.");`,
                    // @formatter:on
                },
                {
                    No: 360,
                    Id: '2',
                    TestName: 'ID\' not given',
                    Params: '/update-by-id/',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain("Please provide id param value");`,
                    // @formatter:on
                },
                {
                    No: 361,
                    Id: '3',
                    TestName: 'give wrong key name to set value',
                    Params: '/update-by-id/1',
                    Body: {
                        first_namee: 'Jovan1',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).equals("first_namee");
                        expect(resp.errors[0].type).equals("schemaKeyNotFound");
                    `,
                    // @formatter:on
                },
                {
                    No: 362,
                    Id: '4',
                    TestName: 'Body not given',
                    Params: '/update-by-id/1',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/customer_id";
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals("Please provide update/replace fields in request body.");`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
