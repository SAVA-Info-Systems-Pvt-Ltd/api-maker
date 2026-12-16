import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'PUT UPDATE MANY',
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
                    No: 840,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Update many, find and update same key\'s value',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: 'JOHNNY',
                        },
                        updateData: {
                            first_name: 'BHAVESH',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(2);`,
                    // @formatter:on
                },
                {
                    No: 841,
                    Id: '2',
                    Doc: 'NA',
                    TestName: 'get all data and validate for above API result',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.first_name).not.equals('JOHNNY');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 842,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'find - $in, update many',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            category_id: {
                                $in: [
                                    61764,
                                    30384,
                                ],
                            },
                        },
                        updateData: {
                            name: 'Mariam66',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(2);`,
                    // @formatter:on
                },
                {
                    No: 843,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$in\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.category_id === (61764 || 30384)) {
                                expect(re.name).equals('Mariam66');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 844,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'find - $and',
                    Params: '/update-many',
                    Body: {
                        find: {
                            $and: [
                                {
                                    pincode: 100050,
                                },
                                {
                                    first_name: 'PENELOPE',
                                },
                            ],
                        },
                        updateData: {
                            last_name: 'Mariam66',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 845,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$and\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.pincode === 100050 && re.first_name === "PENELOPE") {
                                expect(re.last_name).equals('Mariam66');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 846,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'find - $or',
                    Params: '/update-many',
                    Body: {
                        find: {
                            $or: [
                                {
                                    pincode: 100050,
                                },
                                {
                                    first_name: 'PENELOPE',
                                },
                            ],
                        },
                        updateData: {
                            last_name: 'Mariam66',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(2);`,
                    // @formatter:on
                },
                {
                    No: 847,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$or\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.pincode === 100050 || re.first_name === "PENELOPE") {
                                expect(re.last_name).equals('Mariam66');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 848,
                    Id: '9',
                    Doc: 'Y',
                    TestName: 'find - $nin',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: {
                                $nin: [
                                    'PENELOPE',
                                    'NICK',
                                ],
                            },
                        },
                        updateData: {
                            last_name: 'Mariam66',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(5);`,
                    // @formatter:on
                },
                {
                    No: 849,
                    Id: '10',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$nin\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (!(re.first_name === "PENELOPE" || re.first_name === "NICK")) {
                                expect(re.last_name).equals('Mariam66');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 850,
                    Id: '11',
                    Doc: 'Y',
                    TestName: 'find - $eq',
                    Params: '/update-many',
                    Body: {
                        find: {
                            first_name: {
                                $eq: 'PENELOPE',
                            },
                        },
                        updateData: {
                            shipping_id: 3,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 851,
                    Id: '12',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$eq\'',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.first_name === "PENELOPE") {
                                expect(re.shipping_id).equals(3);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 852,
                    Id: '13',
                    Doc: 'Y',
                    TestName: 'find - $gt',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            price: {
                                $gt: 42187,
                            },
                        },
                        updateData: {
                            status: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(2);`,
                    // @formatter:on
                },
                {
                    No: 853,
                    Id: '14',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$gt\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.price > 42187) {
                                if (tab.tabSettings.ins === "mongodb") {
                                    expect(re.status).equals(true);
                                } else { expect(re.status).equals(1); }
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 854,
                    Id: '15',
                    Doc: 'Y',
                    TestName: 'find - $gte',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            price: {
                                $gte: 42187,
                            },
                        },
                        updateData: {
                            status: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(3);`,
                    // @formatter:on
                },
                {
                    No: 855,
                    Id: '16',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$gte\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.price >= 42187) {
                                if (tab.tabSettings.ins === "mongodb") {
                                    expect(re.status).equals(true);
                                } else { expect(re.status).equals(1); }
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 856,
                    Id: '17',
                    Doc: 'Y',
                    TestName: 'find - $lt',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            price: {
                                $lt: 42187,
                            },
                        },
                        updateData: {
                            status: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(4);`,
                    // @formatter:on
                },
                {
                    No: 857,
                    Id: '18',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$lt\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.price < 42187) {
                                if (tab.tabSettings.ins === "mongodb") {
                                    expect(re.status).equals(true);
                                } else { expect(re.status).equals(1); }
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 858,
                    Id: '19',
                    Doc: 'Y',
                    TestName: 'find - $lte',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            price: {
                                $lte: 42187,
                            },
                        },
                        updateData: {
                            status: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).gte(0);`,
                    // @formatter:on
                },
                {
                    No: 859,
                    Id: '20',
                    Doc: 'NA',
                    TestName: 'To validate above test \'$lte\'',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.price <= 42187) {
                                if (tab.tabSettings.ins === "mongodb") {
                                    expect(re.status).equals(true);
                                } else { expect(re.status).equals(1); }
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 860,
                    Id: '21',
                    Doc: 'Y',
                    TestName: 'Nested find',
                    Collection: 'customers',
                    Params: '/update-many',
                    Body: {
                        find: {
                            'shipping_id.shipping_id': 4,
                        },
                        updateData: {
                            phone: 777777777,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 861,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Delete all customers data',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            customer_id: {
                                $gt: 0,
                            },
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 862,
                    Id: '102',
                    Doc: 'NA',
                    TestName: 'Add all customers again',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1023']();`,
                    // @formatter:on
                    StatusCode: 201,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins !== "mongodb") {
                            body.forEach((ele)=>{
                                delete ele._id;
                            });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 863,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele) => {
                            expect(ele.customer_id).not.to.be.gt(10);
                        });
                        expect(resp.data.length).eql(10);
                    `,
                    // @formatter:on
                },
                {
                    No: 864,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'Revert 3rd test of products',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            category_id: {
                                $in: [
                                    61764,
                                ],
                            },
                        },
                        updateData: {
                            name: 'Breanne',
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 865,
                    Id: '105',
                    Doc: 'NA',
                    TestName: 'Revert 3rd test of products',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            category_id: {
                                $in: [
                                    30384,
                                ],
                            },
                        },
                        updateData: {
                            name: 'Norberto',
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 866,
                    Id: '106',
                    Doc: 'NA',
                    TestName: 'revert all products status changes',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            name: {
                                $nin: [
                                    'Mariam66',
                                    'Mariam33',
                                    'Mariam23',
                                    'Breanne',
                                    'Norberto',
                                    'Jameson',
                                    'Ramiro',
                                    'Katlyn',
                                    'Blanca',
                                ],
                            },
                        },
                        updateData: {
                            status: 0,
                        },
                    },
                    Success: 200,
                },
                {
                    No: 867,
                    Id: '106',
                    Doc: 'NA',
                    TestName: 'revert all products status changes',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            name: {
                                $nin: [
                                    'Era',
                                    'Bernadine',
                                    'Nicklaus',
                                    'Katelyn',
                                    'Candelario',
                                ],
                            },
                        },
                        updateData: {
                            status: 1,
                        },
                    },
                    Success: 200,
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'array_operation_tests',
                method: 'put',
                ins: 'mongodb',
            },
            tests: [
                {
                    No: 868,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'update in array using $(update)',
                    Params: '/update-many',
                    Body: {
                        find: {
                            customer_id: 1,
                            'ages.age': 21,
                        },
                        updateData: {
                            'ages.$.age': 91,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 869,
                    Id: '2',
                    Doc: 'NA',
                    TestName: 'To validate above test case',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.customer_id === 1) {
                                re.ages.forEach((ag)=>{
                                    if (ag.age===91) expect(ag.age).equals(91);
                                });
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 870,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'sent as string $(update)',
                    Params: '/update-many',
                    Body: {
                        find: {
                            customer_id: 1,
                            'ages.age': '91',
                        },
                        updateData: {
                            'ages.$.age': '44',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 871,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'To validate above test case',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.customer_id === 1) {
                                re.ages.forEach((ag)=>{
                                    if (ag.age===44) expect(ag.age).equals(44);
                                });
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 872,
                    Id: '5',
                    Doc: 'Y',
                    TestName: '$elemMatch, $gte, $lte',
                    Params: '/update-many',
                    Body: {
                        find: {
                            customer_id: 2,
                            ages: {
                                $elemMatch: {
                                    age: {
                                        $gte: 5,
                                    },
                                    birth_year: {
                                        $lte: 4000,
                                    },
                                },
                            },
                        },
                        updateData: {
                            'ages.$.birth_year': 8888,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.updatedRowsCount).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 873,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'To validate above test case',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            if (re.customer_id === 2) {
                                re.ages.forEach((ag)=>{
                                    if (ag.age===5) expect(ag.birth_year).equals(8888);
                                });
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 874,
                    Id: '101',
                    TestName: 'Revert 2 test',
                    Params: '/update-many',
                    Body: {
                        find: {
                            customer_id: 1,
                            'ages.age': '44',
                        },
                        updateData: {
                            'ages.$.age': 21,
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 875,
                    Id: '102',
                    TestName: 'Revert 5 test',
                    Params: '/update-many',
                    Body: {
                        find: {
                            customer_id: 2,
                            ages: {
                                $elemMatch: {
                                    age: {
                                        $gte: 5,
                                    },
                                },
                            },
                        },
                        updateData: {
                            'ages.$.birth_year': 1989,
                        },
                    },
                    StatusCode: 200,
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
                    No: 876,
                    Id: '1',
                    TestName: 'Update unknown property',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            category_id: {
                                $in: [
                                    61764,
                                    30384,
                                ],
                            },
                        },
                        updateData: {
                            first_name: 'BHAVESH',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Property not found in schema for key");
                        expect(resp.errors[0].field).equals('first_name');
                    `,
                    // @formatter:on
                },
                {
                    No: 877,
                    Id: '2',
                    TestName: 'set wrong type value in update',
                    Collection: 'products',
                    Params: '/update-many',
                    Body: {
                        find: {
                            price: {
                                $lte: 42187,
                            },
                        },
                        updateData: {
                            status: 'fals',
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins === "mongodb") {
                            expect(resp.data.updatedRowsCount).gte(0);
                        } else {
                            expect(resp.errors[0].message).contains('is not a valid number for key');
                        }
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
                method: 'put',
            },
            tests: [
                {
                    No: 6574,
                    Id: '1',
                    TestName: 'Rows to change',
                    Method: 'post',
                    Params: '/save-single-or-multiple?returnData=false',
                    Body: [
                        { id: 9021, name: 'RD_UM' },
                        { id: 9022, name: 'RD_UM' },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ savedRowsCount: 2 });`,
                    // @formatter:on
                },
                {
                    No: 6575,
                    Id: '2',
                    TestName: 'An update of many rows answers how many, and no row',
                    Params: '/update-many',
                    Body: {
                        find: {
                            name: 'RD_UM',
                        },
                        updateData: {
                            name: 'RD_UN',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ updatedRowsCount: 2 });`,
                    // @formatter:on
                },
                {
                    No: 6576,
                    Id: '3',
                    TestName: 'returnData: true answers the rows find matched before the update, as they are after it',
                    Params: '/update-many',
                    Body: {
                        find: {
                            name: 'RD_UN',
                        },
                        updateData: {
                            name: 'RD_UO',
                        },
                        returnData: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.updatedRowsCount).equals(2);
                        expect(resp.data.updatedRows.map((row) => row.name)).eql(['RD_UO', 'RD_UO']);
                    `,
                    // @formatter:on
                },
                {
                    No: 6577,
                    Id: '4',
                    TestName: 'The changed rows go',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_UO',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deletedRowsCount: 2 });`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
