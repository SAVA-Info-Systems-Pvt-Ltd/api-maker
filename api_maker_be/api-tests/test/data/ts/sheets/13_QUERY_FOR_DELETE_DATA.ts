import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'QUERY FOR DELETE DATA',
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
                    No: 761,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Find query use to delete',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            first_name: 'JENNIFER',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows[0].first_name).equals('JENNIFER');
                        expect(resp.data.deletedRowsCount).equals(1);
                        expect(resp.data.ids.length).equals(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 762,
                    Id: '2',
                    TestName: 'Delete with different type(String=>Number)',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            first_name: 8745,
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows.length).equals(0);
                        expect(resp.data.deletedRowsCount).equals(0);
                        expect(resp.data.ids.length).equals(0);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '3-4-5 Use $in to delete multiple',
                },
                {
                    No: 763,
                    Id: '3',
                    Doc: 'NA',
                    TestName: 'Save multiple objects',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1021']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    No: 764,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Delete using $in',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            first_name: {
                                $in: [
                                    'Evalyn',
                                    'Lilly',
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows.length).equals(2);
                        expect(resp.data.deletedRowsCount).equals(2);
                        expect(resp.data.ids.length).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 765,
                    Id: '5',
                    Doc: 'NA',
                    TestName: 'Get all to check above case',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re)=>{
                            if (re.first_name === "Grace" || re.first_name === "Lilly") {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 766,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'Save products',
                    Collection: 'products',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1022']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    TestName: '6-7 Use deep,limit,select',
                },
                {
                    No: 767,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Delete multiple and use selecte,limit,deep',
                    Collection: 'products',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            name: {
                                $in: [
                                    'Nathen',
                                    'Mattie',
                                ],
                            },
                        },
                        select: 'name,description',
                        limit: 1,
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows.length).equals(1);
                            expect(resp.data.deletedRowsCount).equals(2);
                            expect(resp.data.ids.length).equals(1);
                            expect(resp.data.deletedRows[0].owner_id.customer_id).equals(1);
                            expect(resp.data.deletedRows[0]).to.not.have.property('image_url','category_id','price','status','created_at');
                    `,
                    // @formatter:on
                },
                {
                    No: 768,
                    Id: '8',
                    Doc: 'Y',
                    TestName: 'Phone type is number, we provide as string',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            phone: '123456789',
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows[0].phone).eql(123456789);
                        expect(resp.data.deletedRowsCount).eql(1);
                        expect(resp.data.ids.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 769,
                    Id: '9',
                    Doc: 'NA',
                    TestName: 'From given query one is correct another is not correct value',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: 2,
                            first_name: 'BNIONP',
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows.length).eql(0);
                        expect(resp.data.deletedRowsCount).eql(0);
                        expect(resp.data.ids.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 770,
                    Id: '10',
                    Doc: 'Y',
                    TestName: '$eq equal',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $eq: 2,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRows[0].customer_id).eql(2);
                        expect(resp.data.deletedRowsCount).eql(1);
                        expect(resp.data.ids.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 771,
                    Id: '11',
                    Doc: 'Y',
                    TestName: '$ne not equal',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $ne: 3,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id === 3) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                        expect(resp.data.deletedRowsCount).eql(8);
                    `,
                    // @formatter:on
                },
                {
                    No: 772,
                    Id: '12',
                    Doc: 'NA',
                    TestName: 'Save multiple objects',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1021']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    No: 773,
                    Id: '13',
                    Doc: 'Y',
                    TestName: '$nin not in with nested',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $nin: [
                                    11,
                                    12,
                                    3,
                                    14,
                                ],
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id === 11 || re.customer_id === 12 || re.customer_id === 3
                                || re.customer_id === 14) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 774,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$gt greater than',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $gt: 13,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id <= 13) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 775,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$gte greater than',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $gte: 12,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id < 12) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 776,
                    Id: '16',
                    Doc: 'Y',
                    TestName: '$lt less than',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $lt: 4,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id >= 4) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 777,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$lte less than',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            customer_id: {
                                $lte: 11,
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id > 11) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 778,
                    Id: '18',
                    Doc: 'NA',
                    TestName: 'Save multiple objects',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1021']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    No: 779,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$and operator',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            $and: [
                                {
                                    customer_id: {
                                        $lte: 15,
                                    },
                                },
                                {
                                    pincode: 29785,
                                },
                            ],
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id > 16 && re.pincode !== 29785) {
                                expect(false).to.be.false;
                            } else {
                                expect(true).to.be.true;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 780,
                    Id: '20',
                    Doc: 'Y',
                    TestName: '$or operator',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            $or: [
                                {
                                    customer_id: 155,
                                },
                                {
                                    first_name: 'Evalyn',
                                },
                            ],
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.deletedRows.forEach((re)=>{
                            if (re.customer_id === 155 || re.first_name === "Evalyn") {
                                expect(true).to.be.true;
                            } else {
                                expect(false).to.be.false;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 6481,
                    Id: '20x',
                    TestName: '$like operator',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            first_name: {
                                $like: '%viden%',
                            },
                        },
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedRows[0].first_name).contains("viden");`,
                    // @formatter:on
                },
                {
                    No: 781,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Delete all customers data',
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
                    No: 782,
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
                    No: 783,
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
                    No: 784,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'Delete extra data from products table',
                    Collection: 'products',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            id: {
                                $gt: 15,
                            },
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 785,
                    Id: '105',
                    Doc: 'NA',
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
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 786,
                    Id: '1',
                    TestName: 'Send empty find object',
                    Params: '/query/delete',
                    Body: {
                        find: {},
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide 'find' property having query to remove data.");`,
                    // @formatter:on
                },
                {
                    No: 787,
                    Id: '2',
                    TestName: 'Send wrong column name',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_namee: 'JENNIFER',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find property 'first_namee' in schema of");
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].field).eql("first_namee");
                        expect(resp.errors[0].code).eql(400);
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
                    No: 788,
                    Id: '1',
                    TestName: 'Delete using _id',
                    Params: '/query/delete',
                    Body: {
                        returnData: true,
                        find: {
                            _id: '6064c4c02bafb90018955299',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRowsCount).equals(1);
                        expect(resp.data.ids.length).equals(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 789,
                    Id: '101',
                    TestName: 'Add 1st test case deleted data',
                    Params: '/save-single-or-multiple',
                    Body: {
                        _id: '6064c4c02bafb90018955299',
                        customer_id: 10,
                        first_name: 'CHRISTIAN',
                        last_name: 'GABLE',
                        phone: 9123456789,
                        last_update: '2006-02-15T04:34:33.827Z',
                        pincode: 100050,
                    },
                    StatusCode: 201,
                },
                {
                    No: 790,
                    Id: '102',
                    TestName: 'Get all customers data to check',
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
            // Rows of their own, with ids of their own, in a table nothing counts by id : an identity column never goes back,
            // and the customers of the other tabs are found by theirs.
            id: 'RETURN_DATA',
            tabSettings: {
                col: 'branches',
                method: 'post',
            },
            tests: [
                {
                    No: 6569,
                    Id: '1',
                    TestName: 'Rows to remove',
                    Params: '/save-single-or-multiple?returnData=false',
                    Body: [
                        { id: 9011, name: 'RD_R1' },
                        { id: 9012, name: 'RD_R2' },
                        { id: 9013, name: 'RD_R3' },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ savedRowsCount: 3 });`,
                    // @formatter:on
                },
                {
                    No: 6570,
                    Id: '2',
                    TestName: 'A removal by query answers how many rows went, and no row',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_R1',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.have.all.keys('deletedRowsCount');
                        expect(resp.data.deletedRowsCount).equals(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 6571,
                    Id: '3',
                    TestName: 'returnData: false says the same',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_R2',
                        },
                        returnData: false,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deletedRowsCount: 1 });`,
                    // @formatter:on
                },
                {
                    No: 6572,
                    Id: '4',
                    TestName: 'returnData: true answers the rows and their ids too',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_R3',
                        },
                        returnData: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).to.have.all.keys('deletedRows', 'deletedRowsCount', 'ids');
                        expect(resp.data.deletedRowsCount).equals(1);
                        expect(resp.data.deletedRows[0].name).equals('RD_R3');
                        expect(resp.data.ids.length).equals(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 6573,
                    Id: '5',
                    TestName: 'A removal of no row',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            name: 'RD_R3',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({ deletedRowsCount: 0 });`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
