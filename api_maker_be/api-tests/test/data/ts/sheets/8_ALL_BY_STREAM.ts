import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'ALL BY STREAM',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 6479,
                    Id: '0x',
                    Doc: 'Y',
                    TestName: 'get by first_name',
                    Params: '/stream',
                    QueryParams: {
                        first_name: 'NICK',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('NICK');`,
                    // @formatter:on
                },
                {
                    No: 569,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simply Get All',
                    Params: '/stream',
                    StatusCode: 200,
                    DataCount: 0,
                },
                {
                    No: 570,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Simple Get By Id',
                    Params: '/stream',
                    QueryParams: {
                        customer_id: 1,
                    },
                    StatusCode: 200,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).equals(1);`,
                    // @formatter:on
                },
                {
                    No: 571,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Get with query parameter and get multiple data',
                    Params: '/stream',
                    QueryParams: {
                        first_name: 'PENELOPE',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item.first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 572,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'SAVE Data Sample',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'MAYUR',
                        last_name: 'PATEL',
                        phone: 22433456789,
                        pincode: 159878,
                        shipping_id: 2,
                        last_update: '2006-02-15T04:34:33.827Z',
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).equals('MAYUR');`,
                    // @formatter:on
                },
                {
                    No: 573,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Get Saved Row',
                    Params: '/stream',
                    QueryParams: {
                        first_name: 'MAYUR',
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                },
                {
                    No: 574,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'Delete Save Row',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            first_name: 'MAYUR',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 6480,
                    Id: '6x',
                    Doc: 'NA',
                    TestName: 'Get Saved Row Again',
                    Params: '/stream',
                    QueryParams: {
                        first_name: 'MAYUR',
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 0,
                },
                {
                    No: 575,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Bulk Insert multiple records',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1020']();`,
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
                    No: 576,
                    Id: '9',
                    Doc: 'Y',
                    TestName: 'Add limit query parameter and get limited data',
                    Params: '/stream',
                    QueryParams: {
                        limit: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                    DataCount: 2,
                },
                {
                    No: 577,
                    Id: '10',
                    Doc: 'Y',
                    TestName: 'Add single sort query parameter and get only selected columns data',
                    Params: '/stream',
                    QueryParams: {
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `expect(item).to.have.property('first_name');`,
                    // @formatter:on
                },
                {
                    No: 578,
                    Id: '11',
                    Doc: 'Y',
                    TestName: 'Add multiple sort query parameter and get only selected columns data',
                    Params: '/stream',
                    QueryParams: {
                        select: 'first_name, last_name, phone',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    ValidateEachItem: `
                        expect(item).to.have.property('first_name');
                        expect(item).to.have.property('last_name');
                        expect(item).to.have.property('phone');
                    `,
                    // @formatter:on
                },
                {
                    No: 579,
                    Id: '12',
                    Doc: 'Y',
                    TestName: 'find query parameter and get data',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            first_name: 'PENELOPE',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 580,
                    Id: '13',
                    Doc: 'NA',
                    TestName: 'Give wrong query parameter name and get error (BUG)',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            first_namee: 'PENELOPE',
                        },
                    },
                    StatusCode: 400,
                    ErrorsCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.httpStatus).equals(400);
                        expect(resp.errors[0].field).equals('first_namee');
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'API QUERY PARAM library test cases',
                    Params: '/stream',
                },
                {
                    No: 581,
                    Id: '14',
                    Doc: 'Y',
                    TestName: '$eq, key=val, type=public',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id=3',
                    StatusCode: 200,
                    Success: true,
                    DataCount: 1,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].customer_id).equals(3);`,
                    // @formatter:on
                },
                {
                    No: 582,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$gt, key>val, count>5',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id>3',
                    StatusCode: 200,
                    Success: true,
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
                    No: 583,
                    Id: '16',
                    Doc: 'Y',
                    TestName: '$gte, key>=val, rating>=9.5',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id>=3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=>o.customer_id===3)).customer_id).equals(3);
                        resp.data.forEach((res)=>{
                            expect(res.customer_id).not.equal(1);
                            expect(res.customer_id).not.equal(2);
                        })
                    `,
                    // @formatter:on
                },
                {
                    No: 584,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$lt, key>val, createdAt<2016-01-01',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id>3&phone<5123456789',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        expect(resp.data[0].customer_id).equals(4);
                        expect(resp.data[1].customer_id).equals(5);
                    `,
                    // @formatter:on
                },
                {
                    No: 585,
                    Id: '18',
                    Doc: 'Y',
                    TestName: '$lte, key<=val, score<=-5',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id<=3',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.customer_id).lte(3);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 586,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$ne, key!=val, status!=success',
                    Params: '/stream',
                    QueryParamsStr: 'first_name!=JENNIFER',
                    StatusCode: 200,
                    Success: true,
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
                    No: 587,
                    Id: '20',
                    Doc: 'Y',
                    TestName: '$nin, key!=val1,val2, lang!=fr,en',
                    Params: '/stream',
                    QueryParamsStr: 'first_name!=JENNIFER,PENELOPE',
                    StatusCode: 200,
                    Success: true,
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
                    No: 588,
                    Id: '21',
                    Doc: 'Y',
                    TestName: '$gt, key=val, count>5.5 POSTGRES getting error',
                    Params: '/stream',
                    QueryParamsStr: 'customer_id>1.3',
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
                    No: 589,
                    Id: '22',
                    Doc: 'Y',
                    TestName: 'Use \'deep\' to get Deep data, with limit',
                    Params: '/stream',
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
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            query.deep[0].t_col = "public.products"
                        }
                    `,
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
                    No: 590,
                    Id: '23',
                    Doc: 'Y',
                    TestName: 'Limit, Skip, Sort, Find, Select',
                    Collection: 'products',
                    Params: '/stream',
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
                    Validate: `
                        expect(resp.data.length).equals(5);
                        let categories = [56572,89355, 54108, 74408];
                        let length = 0;
                        for(let i=0, l=resp.data.length-1; i<l; i++){
                            expect(resp.data[i].price>=resp.data[i+1].price).to.be.true;
                            expect(resp.data[i].id>=resp.data[i+1].id).to.be.true;    expect(resp.data[i]).to.not.have.property('description','image_url','created_at','status');
                            expect(categories).to.include(resp.data[i].category_id);
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 591,
                    Id: '24',
                    Doc: 'NA',
                    TestName: 'first_name>NAME',
                    Params: '/stream',
                    QueryParamsStr: 'first_name>ED',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 592,
                    Id: '25',
                    Doc: 'NA',
                    TestName: 'first_name>ED,NICK Comma \',\' convert above request in \'IN\' query',
                    Params: '/stream',
                    QueryParamsStr: 'first_name>ED,NICK',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first_name).equals('NICK');
                        expect(resp.data[1].first_name).equals('ED');
                    `,
                    // @formatter:on
                },
                {
                    No: 593,
                    Id: '26',
                    Doc: 'NA',
                    TestName: 'first_name>NICK PENELOPE It will search for PENELOPE only',
                    Params: '/stream',
                    QueryParamsStr: 'first_name>NICK PENELOPE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equals('PENELOPE');`,
                    // @formatter:on
                },
                {
                    TestName: 'Headers test cases',
                    Params: '/stream',
                },
                {
                    No: 594,
                    Id: '28',
                    TestName: 'x-am-response-case',
                    Params: '/stream',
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
                    Validate: `

                        if(tab.tabSettings.ins === "mongodb") {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'id', 'lastName', 'lastUpdate', 'phone',
                            'pincode','shippingId');
                        } else {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'lastName', 'lastUpdate', 'phone','pincode','shippingId');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 595,
                    Id: '30',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    Params: '/stream',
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
                    Validate: `
                        expect(resp).to.have.property('meta');
                        expect(resp.meta).to.have.any.key('executionTime');
                    `,
                    // @formatter:on
                },
                {
                    No: 6612,
                    Id: '30A',
                    TestName: 'x-am-meta: true from outside the admin panel : the answer has no meta',
                    Params: '/stream',
                    QueryParams: {
                        limit: 1,
                    },
                    Headers: {
                        'x-am-meta': 'true',
                    },
                    OutsideThePanel: true,
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).to.not.have.any.key('meta');
                        expect(resp.data).to.have.lengthOf(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 6613,
                    Id: '30B',
                    TestName: 'no x-am-meta : the answer has no meta',
                    Params: '/stream',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).to.not.have.any.key('meta');
                        expect(resp.data).to.have.lengthOf(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 596,
                    Id: '43',
                    TestName: 'x-am-response-case using in deep',
                    Params: '/stream',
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
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            query.deep[0].t_col = "public.products"
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `

                        if(tab.tabSettings.ins === "mongodb") {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'id', 'lastName', 'lastUpdate', 'phone',
                            'pincode','shippingId');
                           expect(resp.data[0].customerId).to.have.any.keys('categoryId','ownerId');
                        } else {
                           expect(resp.data[0]).to.have.all.keys('customerId', 'firstName', 'lastName', 'lastUpdate', 'phone','pincode','shippingId');
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 597,
                    Id: '44',
                    TestName: 'do not define \'t_key\' it will take primaryKey',
                    Collection: 'products',
                    Params: '/stream',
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
                    PreHook: `
                        if (tab.tabSettings.ins === "postgresql") {
                            query.deep[0].t_col = "public.customers"
                        }
                    `,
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
                    TestName: 'For ticket 58',
                },
                {
                    No: 598,
                    Id: '45',
                    Doc: 'Y',
                    TestName: '$eq use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            first_name: {
                                $eq: 'JENNIFER',
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.first_name).eql('JENNIFER');}`,
                    // @formatter:on
                },
                {
                    No: 599,
                    Id: '46',
                    Doc: 'Y',
                    TestName: '$in use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            first_name: {
                                $in: [
                                    'JENNIFER',
                                    'JOHNNY',
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(['JENNIFER','JOHNNY']).that.includes(item.first_name);}`,
                    // @formatter:on
                },
                {
                    No: 600,
                    Id: '47',
                    Doc: 'Y',
                    TestName: '$gt use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $gt: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).gt(3);}`,
                    // @formatter:on
                },
                {
                    No: 601,
                    Id: '48',
                    Doc: 'Y',
                    TestName: '$gte use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $gte: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).gte(3);}`,
                    // @formatter:on
                },
                {
                    No: 602,
                    Id: '49',
                    Doc: 'Y',
                    TestName: '$lt use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $lt: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).lt(3);}`,
                    // @formatter:on
                },
                {
                    No: 603,
                    Id: '50',
                    Doc: 'Y',
                    TestName: '$lte use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $lte: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).lte(3);}`,
                    // @formatter:on
                },
                {
                    No: 604,
                    Id: '51',
                    Doc: 'Y',
                    TestName: '$ne use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            shipping_id: {
                                $ne: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(item.shipping_id).not.eql(3);}`,
                    // @formatter:on
                },
                {
                    No: 605,
                    Id: '52',
                    Doc: 'Y',
                    TestName: '$nin use in find',
                    Params: '/stream',
                    QueryParams: {
                        find: {
                            first_name: {
                                $nin: [
                                    'JENNIFER',
                                    'JOHNNY',
                                ],
                            },
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `for (let item of resp.data) {expect(['JENNIFER','JOHNNY']).to.not.includes(item.first_name);}`,
                    // @formatter:on
                },
                {
                    TestName: '53 to 61 For ticket 572',
                },
                {
                    No: 606,
                    Id: '53',
                    TestName: 'Create Pre hook in GEN_GET_ALL_STREAM, with return String',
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
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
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
                    No: 607,
                    Id: '54',
                    TestName: 'Call Schema_get_all and we got return String value from Pre_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/stream";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql("ABC");`,
                    // @formatter:on
                },
                {
                    No: 608,
                    Id: '55',
                    TestName: 'Update Pre hook in GEN_GET_ALL_STREAM, with return null',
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
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.preHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 609,
                    Id: '56',
                    TestName: 'Call Schema_get_all and we got return null value from Pre_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/stream";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql('null');`,
                    // @formatter:on
                },
                {
                    No: 610,
                    Id: '57',
                    TestName: 'update Post hook in SCHEMA_GET_ALL_STREAM, with return original data. Because in stream API we can not do anything in response.',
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
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 611,
                    Id: '58',
                    TestName: 'Call Schema_get_all and we got return String value from Post_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/stream";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 612,
                    Id: '59',
                    TestName: 'Update Post hook in SCHEMA_GET_ALL_STREAM, with return original data. Because in stream API we can not do anything in response.',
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
                        body.apiId = "SCHEMA_GET_ALL_STREAM";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.postHooks.length).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 613,
                    Id: '60',
                    TestName: 'Call SCHEMA_GET_ALL_STREAM and we got return null value from Post_hook',
                    Collection: 'products',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + "/stream";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 614,
                    Id: '61',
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
                    TestName: 'For ticket 728',
                },
                {
                    No: 615,
                    Id: '62',
                    TestName: 'Jyare aapde GET_ALL ma deep ma kai pan khotu aapyu hoy to e error mare che. Pan jo e time aapde getTotalCount:true aapyu hoy to e deep vadi error and getTotalCount ni value and data aava joie',
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+'?getTotalCount=true&deep=[{"s_key": "customer_id","t_col": "productss","t_key": "owner_id"}]';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(resp.totalCount).gte(1);
                        expect(resp.errors[0].message).contains("Unable to find schema for ");
                    `,
                    // @formatter:on
                },
                {
                    No: 616,
                    Id: '101',
                    TestName: 'Delete all extra data',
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
                    No: 617,
                    Id: '102',
                    TestName: 'Get all data to test above test',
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
                col: 'customers',
                method: 'get',
                ins: 'mongodb',
            },
            tests: [],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 618,
                    Id: '1',
                    TestName: 'Give wrong first_namee',
                    Params: '/stream',
                    QueryParams: {
                        first_namee: 'NICK',
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).equals('first_namee');
                        expect(resp.errors[0].type).equals('schemaKeyNotFound');
                        expect(resp.errors[0].code).equals(400);
                        expect(resp.errors[0].message).contains("Unable to find property 'first_namee' in schema of");
                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
