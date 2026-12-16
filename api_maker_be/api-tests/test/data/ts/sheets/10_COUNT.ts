import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'COUNT',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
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
                    No: 681,
                    Id: '1',
                    TestName: 'Simple get count',
                    Params: '/count',
                    Body: {
                        find: {
                            customer_id: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 682,
                    Id: '2',
                    TestName: '$in to get multiple data count',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $in: [
                                    1,
                                    2,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).gte(5);`,
                    // @formatter:on
                },
                {
                    No: 683,
                    Id: '3',
                    TestName: '$gt greater than',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $gt: 4,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 684,
                    Id: '4',
                    TestName: '$gte greater or equal than',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $gte: 4,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 685,
                    Id: '5',
                    TestName: '$lt less than',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $lt: 2,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(3);`,
                    // @formatter:on
                },
                {
                    No: 686,
                    Id: '6',
                    TestName: '$lte less than',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $lte: 2,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(5);`,
                    // @formatter:on
                },
                {
                    No: 687,
                    Id: '7',
                    TestName: '$like',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: {
                                $like: '%HNN%',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 688,
                    Id: '8',
                    TestName: '$eq equals',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: {
                                $eq: 'JOHNNY',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 689,
                    Id: '9',
                    TestName: '$ne not equal',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: {
                                $ne: 'JOHNNY',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).gte(8);`,
                    // @formatter:on
                },
                {
                    No: 690,
                    Id: '10',
                    TestName: '$nin not in with nested',
                    Collection: 'products',
                    Params: '/count',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $nin: [
                                    1,
                                    2,
                                    3,
                                    4,
                                    5,
                                    6,
                                    7,
                                    8,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 691,
                    Id: '11',
                    TestName: '$and',
                    Collection: 'products',
                    Params: '/count',
                    Body: {
                        find: {
                            $and: [
                                {
                                    'owner_id.customer_id': 1,
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 692,
                    Id: '12',
                    TestName: '$or',
                    Collection: 'products',
                    Params: '/count',
                    Body: {
                        find: {
                            $or: [
                                {
                                    'owner_id.customer_id': 1,
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(4);`,
                    // @formatter:on
                },
                {
                    No: 693,
                    Id: '13',
                    TestName: '$in Operator with empty array',
                    Collection: 'products',
                    Params: '/count',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data).to.be.empty;
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 694,
                    Id: '14',
                    TestName: 'use % after text',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: {
                                $like: 'JOHN%',
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length>0);
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].first_name).contains('JOHN');
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 695,
                    Id: '15',
                    TestName: 'Check with multiple columns, value of column are small-case',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: 'PENELOPE',
                            last_name: 'GUINESS',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 696,
                    Id: '16',
                    TestName: 'Search with all given columns',
                    Params: '/count',
                    Body: {
                        find: {
                            customer_id: 1,
                            first_name: 'PENELOPE',
                            last_name: 'GUINESS',
                            phone: 123456789,
                            pincode: 100050,
                            shipping_id: 1,
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 697,
                    Id: '17',
                    TestName: 'Search with String value which is number in db',
                    Params: '/count',
                    Body: {
                        find: {
                            phone: '123456789',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 698,
                    Id: '18',
                    TestName: 'Set floating number as $gt value Postgresql getting error',
                    Params: '/count',
                    Body: {
                        find: {
                            shipping_id: {
                                $gt: 2.2,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "postgresql") {
                            } else {
                        expect(resp.data).eql(4);}
                    `,
                    // @formatter:on
                },
                {
                    No: 699,
                    Id: '19',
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
                            if (item.name === "S3 Service") this.temp['common-19-id'] = item._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 700,
                    Id: '20',
                    TestName: 'x-am-get-encrypted-data:get_data_and_encryption',
                    Params: '/count',
                    Body: {
                        find: {},
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_data_and_encryption',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).gt(0);
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 701,
                    Id: '21',
                    TestName: 'x-am-get-encrypted-data:get_only_encryption',
                    Params: '/count',
                    Body: {
                        find: {},
                    },
                    Headers: {
                        'x-am-get-encrypted-data': 'get_only_encryption',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).null;
                        expect(resp).to.have.any.key('encryptedData');
                    `,
                    // @formatter:on
                },
                {
                    No: 702,
                    Id: '22',
                    TestName: 'x-am-content-type-response\': \'text/xml\'',
                    Params: '/count',
                    Body: {
                        find: {},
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
                    No: 703,
                    Id: '23',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/count',
                    Body: {
                        find: {},
                    },
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain('data');`,
                    // @formatter:on
                },
                {
                    No: 704,
                    Id: '101',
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
                {
                    No: 705,
                    Id: '102',
                    TestName: 'Get all products to test above test',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.id).not.to.be.gt(15);
                        });
                        expect(resp.data.length).eql(15);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'post',
                ins: 'mongodb',
            },
            tests: [
                {
                    No: 706,
                    Id: '1',
                    TestName: 'Simple get count by id.',
                    Params: '/count',
                    Body: {
                        find: {
                            _id: '60ae24c8c37cd955cc144162',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 707,
                    Id: '101',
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
                method: 'post',
            },
            tests: [
                {
                    No: 708,
                    Id: '1',
                    TestName: 'Add blank find object',
                    Params: '/count',
                    Body: {
                        find: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).gte(10);`,
                    // @formatter:on
                },
                {
                    No: 709,
                    Id: '2',
                    TestName: 'Add blank object in column name',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: {},
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eq(0);`,
                    // @formatter:on
                },
                {
                    No: 710,
                    Id: '3',
                    TestName: 'Add empty string as column value Note: first_name is string in db so we got 0 count',
                    Params: '/count',
                    Body: {
                        find: {
                            first_name: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 711,
                    Id: '4',
                    TestName: 'Add empty string as column value Note: phone is number in db and we provide empty string so we got error',
                    Params: '/count',
                    Body: {
                        find: {
                            phone: '',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql("invalidValue");
                        expect(resp.errors[0].field).eql("phone");
                    `,
                    // @formatter:on
                },
                {
                    No: 712,
                    Id: '5',
                    TestName: 'Nothing send in body',
                    Params: '/count',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide find object.");`,
                    // @formatter:on
                },
                {
                    No: 713,
                    Id: '101',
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
    ],
};

export default data;
