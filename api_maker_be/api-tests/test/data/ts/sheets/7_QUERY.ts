import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'QUERY',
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
                    No: 394,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simple db query',
                    Params: '/query',
                    Body: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 395,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Find, Skip, Limit, Sort, Select, Deep',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [
                                    1,
                                    2,
                                    3,
                                ],
                            },
                        },
                        skip: 1,
                        limit: 4,
                        sort: 'price',
                        select: 'name, owner_id, id, price',
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'customer_id',
                                select: 'customer_id,first_name',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            body.deep[0].t_col = "public.customers"
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let customer_ids = [1,2,3];
                        expect(resp.data.length).equals(4);
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price<=resp.data[i+1].price).to.be.true;
                            expect(resp.data[i]).to.include.all.keys('id','name','price','owner_id');
                            expect(customer_ids).to.include(resp.data[i].owner_id.customer_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 396,
                    Id: '3',
                    Doc: 'Y',
                    TestName: '$not operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $not: {
                                    $in: [
                                        1,
                                        2,
                                        3,
                                        4,
                                        5,
                                        6,
                                        7,
                                        8,
                                        9,
                                    ],
                                },
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let owner_ids = [1,2,3,4,5,6,7,8,9];
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(owner_ids).to.include(resp.data[i].owner_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 397,
                    Id: '4',
                    TestName: 'Compare columns',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $gt: ['$id', '$owner_id'],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].id>resp.data[i].owner_id).to.be.true;
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 398,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Provide deep information in schema',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].owner_id.customer_id) {
                                expect(resp.data[i].owner_id).to.have.property('customer_id');
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 399,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'Circular dependancy, flat structure',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            body.deep[0].t_col = "public.customers";
                            body.deep[1].t_col = "public.products";
                            body.deep[2].t_col = "public.customers";
                            body.deep[3].t_col = "public.products";
                        }
                        for( let item of body.deep) {
                            item.t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                            item.t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].owner_id?.customer_id?.owner_id?.customer_id) {
                                expect(resp.data[i].owner_id.customer_id.owner_id.customer_id).to.have.property('owner_id');
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 400,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Circular dependancy, inherit structure',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1016']();`,
                    // @formatter:on
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            body.deep[0].t_col = "public.customers";
                            body.deep[0].deep[0].t_col = "public.products";
                            body.deep[0].deep[0].deep[0].t_col = "public.customers";
                        }
                        body.deep[0].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].deep[0].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].deep[0].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].owner_id?.customer_id?.owner_id?.customer_id) {
                                expect(resp.data[i].owner_id.customer_id.owner_id).to.have.property('customer_id');
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 401,
                    Id: '8',
                    Doc: 'Y',
                    TestName: 'Deep inheritance',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1017']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            body.deep[0].t_col = "public.orders";
                            body.deep[0].deep[0].t_col = "public.customers";
                            body.deep[0].deep[1].t_col = "public.orders";
                        }
                        body.deep[0].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[0].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[1].t_instance = this.getInstanceNameForTestCase(tab,sheetSettings);
                        body.deep[0].deep[1].t_db = this.getDatabaseNameForTestCase(tab,sheetSettings);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].price.shipping_id && resp.data[i].price.shipping_id) {
                                   expect(resp.data[i].price.shipping_id).to.have.property('pincode');
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Operators tests',
                },
                {
                    No: 402,
                    Id: '9',
                    Doc: 'Y',
                    TestName: '$lt less than operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $lt: 20000,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price<20000);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 403,
                    Id: '10',
                    Doc: 'Y',
                    TestName: '$gt greater than operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $gt: 80000,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price>80000);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 404,
                    Id: '11',
                    Doc: 'Y',
                    TestName: '$gte greater than or equal operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $gte: 60502,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price>=60502);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 405,
                    Id: '12',
                    Doc: 'Y',
                    TestName: '$lte less than or equal operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $lte: 60502,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price<=60502);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 406,
                    Id: '13',
                    Doc: 'Y',
                    TestName: '$eq equals operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $eq: 60502,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price===60502);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 407,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$ne not equals operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $ne: 60502,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price!==60502);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 408,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$nin not in operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            price: {
                                $nin: [
                                    42187,
                                    16047,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price!==42187);
                            expect(resp.data[i].price!==16047);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 409,
                    Id: '16',
                    Doc: 'Y',
                    TestName: '$and operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $and: [
                                {
                                    owner_id: 1,
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].owner_id=1);
                            expect(resp.data[i].price=42187);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 410,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$or operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $or: [
                                {
                                    owner_id: 1,
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].owner_id===1 || resp.data[i].price===42187) {
                                expect(true).to.be.true;
                            } else {
                                expect(false).to.be.false;
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 411,
                    Id: '18',
                    Doc: 'Y',
                    TestName: '$in Operator',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [
                                    1,
                                    2,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let owner_ids = [1,2]
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(owner_ids).to.include(resp.data[i].owner_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 412,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$in Operator with empty array',
                    Collection: 'products',
                    Params: '/query',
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
                    No: 413,
                    Id: '20',
                    Doc: 'Y',
                    TestName: 'Provide deep information in schema with flat structure',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                            {
                                s_key: 'owner_id.shipping_id',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            if (resp.data[i].owner_id.shipping_id) {
                                expect(resp.data[i].owner_id).to.have.property('shipping_id');
                                if (resp.data[i].owner_id.shipping_id.shipping_id) {
                                     expect(resp.data[i].owner_id.shipping_id).to.have.property('shipping_id');
                                 }
                            }
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 414,
                    Id: '21',
                    Doc: 'Y',
                    TestName: 'Like query \'$like\'',
                    Params: '/query',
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
                    TestName: '22-23, create post hook and use it',
                },
                {
                    TestName: 'Nested find operator for ticket 58',
                },
                {
                    No: 415,
                    Id: '24',
                    TestName: 'simple nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': 1,
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re)=>{
                            expect(re.owner_id).equals(1);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 416,
                    Id: '25',
                    Doc: 'Y',
                    TestName: '$or operator in nested find',
                    Collection: 'products',
                    Params: '/query',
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
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(true).to.satisfy(() => {
                                if (re.owner_id === 1 || re.price === 42187) return true;
                                else return false;
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 417,
                    Id: '26',
                    Doc: 'Y',
                    TestName: '$and operator in nested find',
                    Collection: 'products',
                    Params: '/query',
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
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(true).to.satisfy(() => {
                                if (re.owner_id === 1 && re.price === 42187) return true;
                                else return false;
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 418,
                    Id: '27',
                    Doc: 'Y',
                    TestName: '$in operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $in: [
                                    9,
                                    7,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(true).to.satisfy(() => {
                                if (re.owner_id === 7 || re.owner_id === 9) return true;
                                else return false;
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 419,
                    Id: '28',
                    Doc: 'Y',
                    TestName: '$ne operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $ne: 1,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).not.equals(1);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 420,
                    Id: '29',
                    Doc: 'Y',
                    TestName: '$gt operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $gt: 8,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).to.be.above(8);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 421,
                    Id: '30',
                    Doc: 'Y',
                    TestName: '$gte operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $gte: 8,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).to.be.above(7);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 422,
                    Id: '31',
                    Doc: 'Y',
                    TestName: '$lt operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $lt: 8,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).to.be.below(8);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 423,
                    Id: '32',
                    Doc: 'Y',
                    TestName: '$lte operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $lte: 2,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).to.be.below(3);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 424,
                    Id: '33',
                    Doc: 'Y',
                    TestName: '$ne operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $ne: 2,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).not.equals(2);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 425,
                    Id: '34',
                    Doc: 'Y',
                    TestName: '$nin operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $nin: [
                                    2,
                                    4,
                                    6,
                                    8,
                                ],
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(true).to.satisfy(() => {
                                if (re.owner_id.customer_id === 2 || re.owner_id.customer_id === 4 || re.owner_id.customer_id === 6 || re.owner_id.customer_id === 8) return false;
                                else return true;
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 426,
                    Id: '35',
                    Doc: 'Y',
                    TestName: '$eq operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.customer_id': {
                                $eq: 6,
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.customer_id).equals(6);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 427,
                    Id: '36',
                    TestName: '$like operator in nested find',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.first_name': {
                                $like: 'PENE%',
                            },
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {
                            expect(re.owner_id.first_name).contains('PENE');
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '$like operator uses',
                },
                {
                    No: 428,
                    Id: '37',
                    TestName: 'use % after text',
                    Params: '/query',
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
                        resp.data.forEach((re) => {
                            expect(re.first_name).contains('JOHN');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 429,
                    Id: '38',
                    TestName: 'use % before-after text',
                    Params: '/query',
                    Body: {
                        find: {
                            first_name: {
                                $like: '%HNNY%',
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length>0);
                        resp.data.forEach((re) => {
                            expect(re.first_name).contains('HNNY');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 430,
                    Id: '39',
                    Doc: 'Y',
                    TestName: 'Two level deep',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach(element => {
                            if (element.first_name === 'PENELOPE') {
                                expect(element.customer_id.owner_id.id).eql(1);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 431,
                    Id: '40',
                    Doc: 'Y',
                    TestName: 'Three level deep',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id.owner_id.total.price).eql(42187);`,
                    // @formatter:on
                },
                {
                    No: 432,
                    Id: '41',
                    Doc: 'Y',
                    TestName: 'Give string value as customer_id',
                    Params: '/query',
                    Body: {
                        find: {
                            customer_id: '1',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 433,
                    Id: '42',
                    Doc: 'NA',
                    TestName: 'Try to deep with id which is not available',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $and: [
                                {
                                    'owner_id.customer_id': 9999,
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 434,
                    Id: '43',
                    Doc: 'Y',
                    TestName: '$regex test',
                    Params: '/query',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if(tab.tabSettings.ins === "mongodb") {
                                      body.find = {"first_name":{"$regex":"/PENElope/ig"}};
                                    } else if(tab.tabSettings.ins === "postgresql") {
                                      body.find = {"first_name":{"$regex":"PENELO%"}};
                                    } else {
                                      body.find = {"first_name":{"$regex":"PENElo%"}};
                                    }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).eql("PENELOPE");`,
                    // @formatter:on
                },
                {
                    No: 435,
                    Id: '44',
                    Doc: 'Y',
                    TestName: '$like test',
                    Params: '/query',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = {"find":{"first_name":{"$like":"%LOPE"}}};
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).eql("PENELOPE");`,
                    // @formatter:on
                },
                {
                    No: 436,
                    Id: '45',
                    Doc: 'Y',
                    TestName: 'Deep populate from two tables at a time',
                    Collection: 'orders',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1043']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re) => {  if (typeof re.customer_id === 'array') {
                                expect(re.customer_id[0].first_name).elq("NICK");
                                expect(re.product_id).to.be.an('array');  }
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '46,47,48,49,50 ticket 393 test cases',
                },
                {
                    No: 437,
                    Id: '46',
                    Doc: 'NA',
                    TestName: 'Set instance-api-settings for get-by-id customer table',
                    Url: '/sites/instance-api-settings',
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
                        body.collectionName = "products";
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
                    No: 438,
                    Id: '47',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of body yet we get cache',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [
                                    1,
                                    2,
                                    3,
                                ],
                            },
                        },
                        skip: 1,
                        limit: 4,
                        sort: 'price',
                        select: 'name, owner_id, id, price',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('api');`,
                    // @formatter:on
                },
                {
                    No: 439,
                    Id: '48',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of body yet we get cache',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [
                                    1,
                                    2,
                                    3,
                                ],
                            },
                        },
                        skip: 1,
                        limit: 4,
                        sort: 'price',
                        select: 'name, owner_id, id, price',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 440,
                    Id: '49',
                    TestName: 'Get by id and check x-am-data-source: cache, if we change order of body yet we get cache',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            owner_id: {
                                $in: [
                                    1,
                                    2,
                                    3,
                                ],
                            },
                        },
                        sort: 'price',
                        skip: 1,
                        limit: 4,
                        select: 'name, owner_id, id, price',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.headers['x-am-data-source']).eql('cache');`,
                    // @formatter:on
                },
                {
                    No: 441,
                    Id: '50',
                    Doc: 'NA',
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
                    TestName: '51,52 for ticket 460',
                },
                {
                    No: 442,
                    Id: '51',
                    TestName: 'deep also supported as string array',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        deep: [
                            'owner_id',
                        ],
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].owner_id.customer_id).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 443,
                    Id: '52',
                    TestName: 'deep string can contain dot(.) for nested properties. same as s_key',
                    Collection: 'orders',
                    Params: '/query',
                    Body: {
                        deep: [
                            'product_id',
                            'product_id.owner_id',
                            'customer_id',
                        ],
                        limit: 1,
                        find: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id.customer_id).gte(1);
                        expect(resp.data[0].product_id.owner_id.customer_id).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '53 for ticket 456',
                },
                {
                    No: 444,
                    Id: '53',
                    Doc: 'NA',
                    TestName: 'Throw error when property is not found in nested find schema',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            'owner_id.name': 9,
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find property 'name' in schema of ");
                        expect(resp.errors[0].field).eql("name");
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].type).eql("schemaKeyNotFound");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '54 for ticket 466',
                },
                {
                    No: 445,
                    Id: '54',
                    TestName: 'With ```x-am-meta: true``` query_for_get_data from MongoDB > get deep data from any other db',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4060']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-meta': true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.deep[0].t_instance = tab.tabSettings.ins;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].owner_id).to.have.any.key("customer_id");
                        expect(resp.meta).to.have.any.key("executionTime");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 572',
                },
                {
                    No: 446,
                    Id: '55',
                    TestName: 'Create Pre hook, with return String',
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
                        body.apiId = "SCHEMA_POST_QUERY";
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
                    No: 447,
                    Id: '56',
                    TestName: 'Call and we got return String value from Pre_hook',
                    Collection: 'products',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 448,
                    Id: '57',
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
                        body.apiId = "SCHEMA_POST_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 449,
                    Id: '58',
                    TestName: 'Call and we got return null value from Pre_hook',
                    Collection: 'products',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 450,
                    Id: '59',
                    TestName: 'update Post hook in, with return String',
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
                        body.apiId = "SCHEMA_POST_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 451,
                    Id: '60',
                    TestName: 'Call and we got return String value from Post_hook',
                    Collection: 'products',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 452,
                    Id: '61',
                    TestName: 'Update Post hook in, with return null',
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
                        body.apiId = "SCHEMA_POST_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 453,
                    Id: '62',
                    TestName: 'Call and we got return null value from Post_hook',
                    Collection: 'products',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 454,
                    Id: '63',
                    TestName: 'Update Post hook in, with set return in Pre and Post hooks. Post hook override Pre hook and original response',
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
                        body.preHooks = body.postHooks;
                        body.postHooks[0].hookCode=body.postHooks[0].hookCode.replace("$value","Override response from Post Hook");
                        finalUrl = finalUrl + this.temp['common-102-id'];
                        body.apiId = "SCHEMA_POST_QUERY";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.postHooks.length).eql(1);
                        expect(resp.data.preHooks.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 455,
                    Id: '64',
                    TestName: 'Call and we got return Post hook string',
                    Collection: 'products',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('Override response from Post Hook');`,
                    // @formatter:on
                },
                {
                    No: 456,
                    Id: '65',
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
                    TestName: '66 to 68 for ticket 514',
                },
                {
                    No: 457,
                    Id: '66',
                    TestName: 'use Find in Get_all with use \'_id.price\'',
                    Collection: 'managers',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {body = {'find':{'_id.salary':{'$gt':10},'_id.name':{'$ne':'Bhavesh'}}}}
                        else {body = {'find':{'id.salary':{'$gt':10},'id.name':{'$ne':'Bhavesh'}}}}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.salary).gte(10);    expect(item.name).to.not.eql("Bhavesh");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 458,
                    Id: '67',
                    TestName: 'use deep check `_id.manager_id.name`',
                    Collection: 'managers',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {body={'find':{'_id.manager_id.name':'GRACE'}}}
                        else {body={'find':{'id.manager_id.name':'GRACE'}}}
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
                    No: 459,
                    Id: '68',
                    TestName: 'use deep check `_id.manager_id.name` with other query',
                    Collection: 'managers',
                    Params: '/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins==="mongodb") {body={'find':{'_id.manager_id.name':'GRACE','salary':{'$gt':75}}}}
                        else {body={'find':{'id.manager_id.name':'GRACE','salary':{'$gt':75}}}}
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
                    TestName: '69 for ticket 708',
                },
                {
                    No: 460,
                    Id: '69',
                    TestName: 'use $gte and $lte at same time : several operators of one column, on every database',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gt(0);
                        for(let item of resp.data){expect(item.owner_id).gte(1);expect(item.owner_id).lte(5);}
                    `,
                    // @formatter:on
                },
                {
                    TestName: '70 to 74 for ticket 700',
                },
                {
                    No: 461,
                    Id: '70',
                    TestName: 'Deep with only given the source_key name',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].owner_id).have.any.key('customer_id');`,
                    // @formatter:on
                },
                {
                    No: 462,
                    Id: '71',
                    TestName: 'Deep with multiple source_keys name',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].owner_id.shipping_id).have.any.key('total');`,
                    // @formatter:on
                },
                {
                    No: 463,
                    Id: '72',
                    TestName: 'Get data and error if we provide single column name which is wrong',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7052']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let e1 = _.find(resp.errors, o=>o.field==='asdf');
                        let e2 = _.find(resp.errors, o=>o.message==="Unable to find collection for s_key:'asdf', You can provide it in schema or deep by 't_col' property.");
                        expect(e1.type).eql("schemaKeyNotFound");
                        expect(e1.code).eql(400);
                        expect(e1.message).contains("Unable to find property 'asdf' in schema of");
                        expect(e2.code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 464,
                    Id: '73',
                    TestName: 'Get data and error if we provide one right column name and another wrong column name',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7053']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].owner_id).have.any.key('customer_id');
                        expect(resp.errors[0].code).eql(400);
                        expect(resp.errors[0].type).eql('schemaKeyNotFound');
                        expect(resp.errors[0].message).contains("Unable to find property 'customer_id' in schema of");
                        expect(resp.errors[0].field).eql('customer_id');
                    `,
                    // @formatter:on
                },
                {
                    No: 465,
                    Id: '74',
                    TestName: 'Get error if we do not provide the deep details(ins,col,db) in the collection schema',
                    Collection: 'products',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7054']();`,
                    // @formatter:on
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
                    No: 466,
                    Id: '101',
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
                    No: 467,
                    Id: '102',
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
                    No: 468,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Get all customers to test above test',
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
                    No: 469,
                    Id: '1',
                    TestName: '$nor operator $nor is not support in other DB',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $nor: [
                                {
                                    owner_id: {
                                        $in: [
                                            1,
                                            2,
                                            3,
                                            4,
                                            5,
                                            6,
                                            7,
                                            8,
                                            9,
                                        ],
                                    },
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let owner_ids = [1,2,3,4,5,6,7,8,9];
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(owner_ids).to.include(resp.data[i].owner_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    TestName: '$expr test cases (2-6)',
                },
                {
                    No: 470,
                    Id: '2',
                    TestName: '$expr, $eq',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $eq: [
                                    '$owner_id',
                                    1,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].owner_id).equals(1);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 471,
                    Id: '3',
                    TestName: '$expr, $lt',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $lt: [
                                    '$owner_id',
                                    2,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].owner_id).equals(1);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 472,
                    Id: '4',
                    TestName: '$expr, $lte',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $lte: [
                                    '$owner_id',
                                    2,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let owner_ids = [1,2];
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(owner_ids).to.include(resp.data[i].owner_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 473,
                    Id: '5',
                    TestName: '$expr, $gt',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $gt: [
                                    '$owner_id',
                                    9,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].owner_id).gt(9);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 474,
                    Id: '6',
                    TestName: '$expr, $gte',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $expr: {
                                $gte: [
                                    '$owner_id',
                                    9,
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].owner_id).gte(9);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 475,
                    Id: '7',
                    TestName: '$like without % working in only mongodb',
                    Params: '/query',
                    Body: {
                        find: {
                            first_name: {
                                $like: 'JOHN',
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        expect(resp.data.length>0);
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].first_name).contains('JOHN');
                        };
                    `,
                    // @formatter:on
                },
                {
                    TestName: '8 for ticket 459',
                },
                {
                    No: 476,
                    Id: '8',
                    TestName: 'Get data with multiple type in single array',
                    Collection: 'array_operation_tests',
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
                    TestName: '9,10 for ticket 458',
                },
                {
                    No: 477,
                    Id: '9',
                    TestName: 'Provide valid type values in find',
                    Collection: 'array_operation_tests',
                    Params: '/query',
                    Body: {
                        find: {
                            ages: [
                                90,
                            ],
                        },
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).eql('invalidValue');
                        expect(resp.errors[0].field).eql('ages');
                        expect(resp.errors[0].message).eql("Please provide valid value in ages.");
                        expect(resp.errors[0].code).eql(400);
                    `,
                    // @formatter:on
                },
                {
                    No: 478,
                    Id: '10',
                    TestName: 'Find one value from ages array',
                    Collection: 'array_operation_tests',
                    Params: '/query',
                    Body: {
                        find: {
                            ages: [
                                {
                                    age: 20,
                                    birth_year: 1989,
                                    country_id: '63340fae2d89e4540e230b48',
                                },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let foundObj = _.find(resp.data[0].ages, o=>o.age === 20 && o.birth_year === 1989);
                        expect(foundObj.age).eql(20);
                        expect(foundObj.birth_year).eql(1989);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '11 for ticket 457',
                },
                {
                    No: 479,
                    Id: '11',
                    TestName: 's_key & t_key are ObjectId in schema and database',
                    Collection: 'mobiles',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4047']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let store_names = ["Apple store", "One Plus store", "Samsung store"]
                        for (let item of resp.data) {
                            expect(store_names).to.include(item.company_id.store.name);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 480,
                    Id: '101',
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
                    No: 481,
                    Id: '102',
                    TestName: 'Get all customers to test above test',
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
                    No: 482,
                    Id: '1',
                    TestName: 'Wrong key name given in $like',
                    Params: '/query',
                    Body: {
                        find: {
                            name: {
                                $like: '%No%',
                            },
                        },
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find property 'name' in schema of");
                        expect(resp.errors[0].field).eql('name');
                        expect(resp.errors[0].type).eql('schemaKeyNotFound');
                    `,
                    // @formatter:on
                },
                {
                    No: 483,
                    Id: '2',
                    TestName: 'Wrong Key name in \'find\'',
                    Params: '/query',
                    Body: {
                        find: {
                            first_name: 'JENNIFER',
                            name: 456,
                        },
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).contains("Unable to find property 'name' in schema of");
                        expect(resp.errors[0].field).eql('name');
                        expect(resp.errors[0].type).eql('schemaKeyNotFound');
                    `,
                    // @formatter:on
                },
                {
                    No: 484,
                    Id: '3',
                    TestName: 'Nothing given in the Body',
                    Params: '/query',
                    Body: {},
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 485,
                    Id: '3A',
                    TestName: 'Body Empty',
                    Params: '/query',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 486,
                    Id: '4',
                    TestName: 'Give empty find object',
                    Params: '/query',
                    Body: {
                        find: {},
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 487,
                    Id: '5',
                    TestName: 'Give wrong \'findd\' name',
                    Params: '/query',
                    Body: {
                        find: {},
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 488,
                    Id: '6',
                    TestName: 'Added deep into the find object',
                    Params: '/query',
                    Body: {
                        find: {
                            deep: [
                                {
                                    s_key: 'customer_id',
                                    t_col: 'products',
                                    t_key: 'owner_id',
                                },
                            ],
                        },
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).eql('deep.s_key');
                        expect(resp.errors[0].type).eql('schemaKeyNotFound');
                    `,
                    // @formatter:on
                },
                {
                    No: 489,
                    Id: '7',
                    TestName: 'Give wrong field name in the deep',
                    Params: '/query',
                    Body: {
                        find: {},
                        deep: [
                            {
                                s_key: 'customer_idd',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Unable to find property');`,
                    // @formatter:on
                },
                {
                    No: 490,
                    Id: '8',
                    TestName: 'Give \'ss_key\' instead of \'s_key\'',
                    Params: '/query',
                    Body: {
                        find: {},
                        deep: [
                            {
                                ss_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Please provide required ');`,
                    // @formatter:on
                },
                {
                    No: 491,
                    Id: '9',
                    TestName: 'Give wrong key in deep',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {},
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Unable to find property');`,
                    // @formatter:on
                },
                {
                    No: 492,
                    Id: '10',
                    TestName: 'Second level key wrong',
                    Params: '/query',
                    Body: {
                        find: {},
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                            {
                                s_key: 'customer_id.owner_idd',
                                t_col: 'products',
                                t_key: 'owner_id',
                                select: 'owner_id',
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach(element => {
                            if (element.first_name === 'PENELOPE') {
                                expect(element.customer_id.owner_id).eql(1);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 493,
                    Id: '11',
                    TestName: 'Try to deep with Object which is number in schema',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $and: [
                                {
                                    'owner_id.customer_id': {},
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Invalid number in");`,
                    // @formatter:on
                },
                {
                    No: 494,
                    Id: '12',
                    TestName: 'Try to deep with array which is number in schema',
                    Collection: 'products',
                    Params: '/query',
                    Body: {
                        find: {
                            $and: [
                                {
                                    'owner_id.customer_id': [],
                                },
                                {
                                    price: 42187,
                                },
                            ],
                        },
                        deep: [
                            {
                                s_key: 'owner_id',
                                t_col: 'customers',
                                t_key: 'customer_id',
                            },
                        ],
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Please provide valid value in");`,
                    // @formatter:on
                },
                {
                    No: 495,
                    Id: '13',
                    TestName: 'Body without \'find\'',
                    Collection: 'cities',
                    Params: '/query',
                    Body: {
                        state_id: {
                            id: 201,
                            country_id: {
                                id: 301,
                                country_name: 'INDIA',
                            },
                        },
                        id: '501',
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Only ['find', 'sort', 'select', 'skip', 'limit', 'deep', 'find_join', 'set', 'groupBy', 'updateData', 'getTotalCount'] properties are allowed.");`,
                    // @formatter:on
                },
                {
                    No: 496,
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
                },
                {
                    No: 497,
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
    ],
};

export default data;
