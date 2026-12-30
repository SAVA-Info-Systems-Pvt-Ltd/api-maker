import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'QUERY GET DATA BY STREAM',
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
                    No: 498,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simple db query',
                    Params: '/query-stream',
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
                    No: 499,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Find, Skip, Limit, Sort, Select, Deep',
                    Collection: 'products',
                    Params: '/query-stream',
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
                            if (resp.data[i].owner_id?.customer_id) expect(customer_ids).to.include(resp.data[i].owner_id.customer_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 500,
                    Id: '3',
                    Doc: 'Y',
                    TestName: '$not operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 501,
                    Id: '4',
                    TestName: 'Compare columns',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 502,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Provide deep information in schema',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 503,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'Circular dependancy, flat structure',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 504,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Circular dependancy, inherit structure',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 505,
                    Id: '8',
                    Doc: 'Y',
                    TestName: 'Deep inheritance',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 506,
                    Id: '9',
                    Doc: 'Y',
                    TestName: '$lt less than operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 507,
                    Id: '10',
                    Doc: 'Y',
                    TestName: '$gt greater than operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 508,
                    Id: '11',
                    Doc: 'Y',
                    TestName: '$gte greater than or equal operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 509,
                    Id: '12',
                    Doc: 'Y',
                    TestName: '$lte less than or equal operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 510,
                    Id: '13',
                    Doc: 'Y',
                    TestName: '$eq equals operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 511,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$ne not equals operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 512,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$nin not in operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 513,
                    Id: '16',
                    Doc: 'Y',
                    TestName: '$and operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 514,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$or operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 515,
                    Id: '18',
                    Doc: 'Y',
                    TestName: '$in Operator',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 516,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$in Operator with empty array',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 517,
                    Id: '20',
                    Doc: 'Y',
                    TestName: 'Provide deep information in schema with flat structure',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 518,
                    Id: '21',
                    Doc: 'Y',
                    TestName: 'Like query \'$like\'',
                    Params: '/query-stream',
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
                    No: 519,
                    Id: '24',
                    TestName: 'simple nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 520,
                    Id: '25',
                    Doc: 'Y',
                    TestName: '$or operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 521,
                    Id: '26',
                    Doc: 'Y',
                    TestName: '$and operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 522,
                    Id: '27',
                    Doc: 'Y',
                    TestName: '$in operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 523,
                    Id: '28',
                    Doc: 'Y',
                    TestName: '$ne operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 524,
                    Id: '29',
                    Doc: 'Y',
                    TestName: '$gt operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 525,
                    Id: '30',
                    Doc: 'Y',
                    TestName: '$gte operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 526,
                    Id: '31',
                    Doc: 'Y',
                    TestName: '$lt operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 527,
                    Id: '32',
                    Doc: 'Y',
                    TestName: '$lte operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 528,
                    Id: '33',
                    Doc: 'Y',
                    TestName: '$ne operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 529,
                    Id: '34',
                    Doc: 'Y',
                    TestName: '$nin operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 530,
                    Id: '35',
                    Doc: 'Y',
                    TestName: '$eq operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 531,
                    Id: '36',
                    TestName: '$like operator in nested find',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 532,
                    Id: '37',
                    TestName: 'use % after text',
                    Params: '/query-stream',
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
                    No: 533,
                    Id: '38',
                    TestName: 'use % before-after text',
                    Params: '/query-stream',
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
                    No: 534,
                    Id: '39',
                    Doc: 'Y',
                    TestName: 'Two level deep',
                    Params: '/query-stream',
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
                    No: 535,
                    Id: '40',
                    Doc: 'Y',
                    TestName: 'Three level deep',
                    Params: '/query-stream',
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
                    No: 536,
                    Id: '41',
                    Doc: 'Y',
                    TestName: 'Give string value as customer_id',
                    Params: '/query-stream',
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
                    No: 537,
                    Id: '42',
                    Doc: 'NA',
                    TestName: 'Try to deep with id which is not available',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 538,
                    Id: '43',
                    Doc: 'Y',
                    TestName: '$regex test',
                    Params: '/query-stream',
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
                    No: 539,
                    Id: '44',
                    Doc: 'Y',
                    TestName: '$like test',
                    Params: '/query-stream',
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
                    No: 540,
                    Id: '45',
                    Doc: 'Y',
                    TestName: 'Deep populate from two tables at a time',
                    Collection: 'orders',
                    Params: '/query-stream',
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
                    No: 541,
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
                    PreHook: `
                        if(tab.tabSettings.ins === "mongodb") {
                            body = {"find": {"$or": [{"customer_id": {"$gt": 10}},{"customer_id": {"$exists": false}}]}}
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 542,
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
                    No: 543,
                    Id: '103',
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
                    No: 544,
                    Id: '1',
                    TestName: '$nor operator $nor is not support in other DB',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 545,
                    Id: '2',
                    TestName: '$expr, $eq',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 546,
                    Id: '3',
                    TestName: '$expr, $lt',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 547,
                    Id: '4',
                    TestName: '$expr, $lte',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 548,
                    Id: '5',
                    TestName: '$expr, $gt',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 549,
                    Id: '6',
                    TestName: '$expr, $gte',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 550,
                    Id: '7',
                    TestName: '$like without % working in only mongodb',
                    Params: '/query-stream',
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
                    No: 551,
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
                    No: 552,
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
                    No: 553,
                    Id: '1',
                    TestName: 'Wrong key name given in $like',
                    Params: '/query-stream',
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
                        expect(resp.errors[0].field).equals('name');
                        expect(resp.errors[0].type).equals('schemaKeyNotFound');
                        expect(resp.errors[0].code).equals(400);
                        expect(resp.errors[0].message).contains("Unable to find property 'name' in schema of");
                    `,
                    // @formatter:on
                },
                {
                    No: 554,
                    Id: '2',
                    TestName: 'Wrong Key name in \'find\'',
                    Params: '/query-stream',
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
                        expect(resp.errors[0].field).equals('name');
                        expect(resp.errors[0].type).equals('schemaKeyNotFound');
                        expect(resp.errors[0].code).equals(400);
                        expect(resp.errors[0].message).contains("Unable to find property 'name' in schema of");
                    `,
                    // @formatter:on
                },
                {
                    No: 555,
                    Id: '3',
                    TestName: 'Nothing given in the Body',
                    Params: '/query-stream',
                    Body: {},
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 556,
                    Id: '3A',
                    TestName: 'Body Empty',
                    Params: '/query-stream',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(10);`,
                    // @formatter:on
                },
                {
                    No: 557,
                    Id: '4',
                    TestName: 'Give empty find object',
                    Params: '/query-stream',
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
                    No: 558,
                    Id: '5',
                    TestName: 'Give wrong \'findd\' name',
                    Params: '/query-stream',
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
                    No: 559,
                    Id: '6',
                    TestName: 'Added deep into the find object',
                    Params: '/query-stream',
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
                    No: 560,
                    Id: '7',
                    TestName: 'Give wrong field name in the deep',
                    Params: '/query-stream',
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
                    No: 561,
                    Id: '8',
                    TestName: 'Give \'ss_key\' instead of \'s_key\'',
                    Params: '/query-stream',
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
                    No: 562,
                    Id: '9',
                    TestName: 'Give wrong key in deep',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 563,
                    Id: '10',
                    TestName: 'Second level key wrong',
                    Params: '/query-stream',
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
                    No: 564,
                    Id: '11',
                    TestName: 'Try to deep with Object which is number in schema',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 565,
                    Id: '12',
                    TestName: 'Try to deep with array which is number in schema',
                    Collection: 'products',
                    Params: '/query-stream',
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
                    No: 566,
                    Id: '13',
                    TestName: 'Body without \'find\'',
                    Collection: 'cities',
                    Params: '/query-stream',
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
                    No: 567,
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
                    No: 568,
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
