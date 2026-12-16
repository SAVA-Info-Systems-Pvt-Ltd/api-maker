import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'DISTINCT POST',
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
                    No: 736,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simple Distinct by query',
                    Params: '/distinct/first_name/asc',
                    Body: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).greaterThan(0);
                        expect(resp.data[0].first_name).equals('PENELOPE');
                    `,
                    // @formatter:on
                },
                {
                    No: 737,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Blank find object',
                    Params: '/distinct/first_name/asc',
                    Body: {
                        find: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 738,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Find distinct value of category_id using price',
                    Collection: 'products',
                    Params: '/distinct/category_id',
                    Body: {
                        find: {
                            price: 42187,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].category_id).equals(56572);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Operators',
                },
                {
                    No: 739,
                    Id: '4',
                    Doc: 'Y',
                    TestName: '$in use to get distinct',
                    Collection: 'products',
                    Params: '/distinct/category_id',
                    Body: {
                        find: {
                            price: {
                                $in: [
                                    42187,
                                    16047,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(2);
                        expect(resp.data[0].category_id).equals(56572);
                        expect(resp.data[1].category_id).equals(61764);
                    `,
                    // @formatter:on
                },
                {
                    No: 740,
                    Id: '5',
                    Doc: 'Y',
                    TestName: '$eq equals',
                    Collection: 'products',
                    Params: '/distinct/category_id',
                    Body: {
                        find: {
                            price: {
                                $eq: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].category_id).equals(56572);
                    `,
                    // @formatter:on
                },
                {
                    No: 741,
                    Id: '6',
                    Doc: 'Y',
                    TestName: '$gt greater than',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $gt: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price > 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 742,
                    Id: '7',
                    Doc: 'Y',
                    TestName: '$gte greater than and equal',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $gte: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price >= 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 743,
                    Id: '8',
                    Doc: 'Y',
                    TestName: '$lt less than',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $lt: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price < 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 744,
                    Id: '9',
                    Doc: 'Y',
                    TestName: '$lte less than and equal',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $lte: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price <= 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 745,
                    Id: '10',
                    Doc: 'Y',
                    TestName: '$ne not equal',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $ne: 42187,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price !== 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 746,
                    Id: '11',
                    Doc: 'Y',
                    TestName: '$nin not in',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: {
                                $nin: [
                                    42187,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(_.uniqBy(resp.data, 'price')).eql(resp.data);
                        resp.data.forEach((res) => {
                            expect(res.price !== 42187).to.be.true;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 747,
                    Id: '12',
                    Doc: 'Y',
                    TestName: '$and',
                    Collection: 'products',
                    Params: '/distinct/name',
                    Body: {
                        find: {
                            $and: [
                                {
                                    price: 83578,
                                },
                                {
                                    category_id: 74408,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].name).equals('Era');
                    `,
                    // @formatter:on
                },
                {
                    No: 748,
                    Id: '13',
                    Doc: 'Y',
                    TestName: '$or',
                    Collection: 'products',
                    Params: '/distinct/name',
                    Body: {
                        find: {
                            $or: [
                                {
                                    price: 83578,
                                },
                                {
                                    category_id: 74408,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].name).equals('Era');
                    `,
                    // @formatter:on
                },
                {
                    No: 749,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$like',
                    Collection: 'products',
                    Params: '/distinct/owner_id',
                    Body: {
                        find: {
                            description: {
                                $like: '%tral',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].owner_id).equals(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 750,
                    Id: '15',
                    Doc: 'Y',
                    TestName: 'Give Price number as String',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            price: '42187',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).eql(1);
                        expect(resp.data[0].price).equals(42187);
                    `,
                    // @formatter:on
                },
                {
                    No: 751,
                    Id: '101',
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
                {
                    No: 752,
                    Id: '102',
                    Doc: 'Na',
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
                    No: 753,
                    Id: '1',
                    TestName: 'Simple Distinct by query',
                    Params: '/distinct/first_name/asc',
                    Body: {
                        find: {
                            _id: '60ae24c8c37cd955cc144162',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).greaterThan(0);`,
                    // @formatter:on
                },
                {
                    No: 754,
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
                    No: 755,
                    Id: '1',
                    TestName: 'Field not given',
                    Params: '/distinct//',
                    Body: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Please provide field for distinct API');`,
                    // @formatter:on
                },
                {
                    No: 756,
                    Id: '2',
                    TestName: 'Find object not provided',
                    Params: '/distinct/first_name',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Please provide find object.');`,
                    // @formatter:on
                },
                {
                    No: 757,
                    Id: '3',
                    TestName: 'Give invalid field',
                    Params: '/distinct/ids',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Unable to find [ids] columns in schema of');`,
                    // @formatter:on
                },
                {
                    No: 758,
                    Id: '4',
                    TestName: 'Give wrong key name in Find object',
                    Collection: 'products',
                    Params: '/distinct/price',
                    Body: {
                        find: {
                            first_namee: 'PENELOPE',
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contain("Unable to find property 'first_namee' in schema of");
                        expect(resp.errors[0].field).eql("first_namee");
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                        expect(resp.errors[0].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 759,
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
                    No: 760,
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
    ],
};

export default data;
