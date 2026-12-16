import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'AGGREGATE',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'post',
                ins: 'mongodb',
            },
            tests: [
                {
                    TestName: 'convert and validate function will not work for aggregate because user input can be completely diff in request and response both. So can not predict that.',
                    Url: 'https://docs.mongodb.com/v4.4/meta/aggregation-quick-reference/',
                },
                {
                    No: 619,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Basic Aggregation',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$_id',
                                total: {
                                    $sum: '$customer_id',
                                },
                            },
                        },
                        {
                            $match: {
                                total: {
                                    $gt: 1,
                                },
                            },
                        },
                        {
                            $sort: {
                                total: -1,
                            },
                        },
                        {
                            $count: 'CountValue',
                        },
                    ],
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].CountValue).equals(9);`,
                    // @formatter:on
                },
                {
                    No: 620,
                    Id: '2',
                    Doc: 'Y',
                    TestName: '$project stage',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                full_name: {
                                    $toLower: '$first_name',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            expect(res).to.have.property('full_name');
                            expect(res.full_name).equal(res.full_name.toLowerCase());
                            expect(res).to.not.have.property('first_name');
                            expect(res).to.not.have.property('last_name');
                            expect(res).to.not.have.property('customer_id');
                            expect(res).to.not.have.property('phone');
                            expect(res).to.not.have.property('pincode');
                            expect(res).to.not.have.property('shipping_id');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 621,
                    Id: '3',
                    Doc: 'Y',
                    TestName: '$addFields',
                    Params: '/aggregate',
                    Body: [
                        {
                            $addFields: {
                                full_name: {
                                    $concat: [
                                        '$first_name',
                                        ' ',
                                        '$last_name',
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            expect(res).to.have.property('full_name');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 622,
                    Id: '4',
                    Doc: 'Y',
                    TestName: '$bucket',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $bucket: {
                                groupBy: '$price',
                                boundaries: [
                                    10000,
                                    20000,
                                    30000,
                                    40000,
                                    50000,
                                    60000,
                                    70000,
                                    80000,
                                ],
                                default: 'Other',
                                output: {
                                    count: {
                                        $sum: 1,
                                    },
                                    product_details: {
                                        $push: {
                                            name: '$name',
                                            price: '$price',
                                        },
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            expect(res.product_details.length).eql(res.count);
                            res.product_details.forEach((pd)=>{
                                if (res._id !== 'Other') {
                                    expect(pd.price>res._id).to.be.true;
                                    expect(pd.price<(res._id+10000)).to.be.true;
                                }
                                expect(pd).to.have.property('name');
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 623,
                    Id: '5',
                    Doc: 'Y',
                    TestName: '$facet with multiple $bucket',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $facet: {
                                price: [
                                    {
                                        $bucket: {
                                            groupBy: '$price',
                                            boundaries: [
                                                10000,
                                                20000,
                                                30000,
                                                40000,
                                                50000,
                                                60000,
                                                70000,
                                                80000,
                                            ],
                                            default: 'Other',
                                            output: {
                                                count: {
                                                    $sum: 1,
                                                },
                                                product_details: {
                                                    $push: {
                                                        name: '$name',
                                                        price: '$price',
                                                    },
                                                },
                                            },
                                        },
                                    },
                                ],
                                categories: [
                                    {
                                        $bucket: {
                                            groupBy: '$category_id',
                                            boundaries: [
                                                10000,
                                                20000,
                                                30000,
                                                40000,
                                                50000,
                                                60000,
                                                70000,
                                                80000,
                                            ],
                                            default: 'Other',
                                            output: {
                                                count: {
                                                    $sum: 1,
                                                },
                                                product_details: {
                                                    $push: {
                                                        name: '$name',
                                                        id: '$id',
                                                        category_id: '$category_id',
                                                    },
                                                },
                                            },
                                        },
                                    },
                                ],
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data[0].price.forEach((res) => {
                            expect(res.product_details.length).eql(res.count);
                            res.product_details.forEach((pd)=>{
                                if (res._id !== 'Other') {
                                    expect(pd.price>res._id).to.be.true;
                                    expect(pd.price<(res._id+10000)).to.be.true;
                                }
                                expect(pd).to.have.property('name');
                            });
                        });
                        resp.data[0].categories.forEach((ress) => {
                            expect(ress.product_details.length).eql(ress.count);
                            ress.product_details.forEach((pd)=>{
                                if (ress._id !== 'Other') {
                                    expect(pd.category_id>ress._id).to.be.true;
                                    expect(pd.category_id<(ress._id+10000)).to.be.true;
                                }
                                expect(pd).to.have.property('name');
                                expect(pd).to.have.property('id');
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 624,
                    Id: '6',
                    Doc: '6',
                    TestName: '$collStats, latencyStats > histograms, storageStats, count',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $collStats: {
                                latencyStats: {
                                    histograms: true,
                                },
                                storageStats: {},
                                count: {},
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).to.have.property('latencyStats');
                        expect(resp.data[0].latencyStats.reads).to.have.property('histogram');
                        expect(resp.data[0]).to.have.property('storageStats');
                        expect(resp.data[0]).to.have.property('count');
                    `,
                    // @formatter:on
                },
                {
                    No: 625,
                    Id: '7',
                    Doc: 'Y',
                    TestName: '$count',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $match: {
                                price: {
                                    $gt: 80000,
                                },
                            },
                        },
                        {
                            $count: 'price_gt_80000',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].price_gt_80000).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 626,
                    Id: '8',
                    Doc: 'NA',
                    TestName: '$geoNear We do not have db setup',
                },
                {
                    No: 627,
                    Id: '9',
                    Doc: 'Na',
                    TestName: '$graphLookup We do not have db setup',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $graphLookup: {
                                from: 'customers',
                                startWith: '$customer_id',
                                connectFromField: 'owner_id',
                                connectToField: 'customer_id',
                                as: 'reportingHierarchy',
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 628,
                    Id: '10',
                    TestName: '$group',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$first_name',
                                maxPrice: {
                                    $max: '$customer_id',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(_.uniq(resp.data));`,
                    // @formatter:on
                },
                {
                    TestName: 'Test $group 11-12-13',
                },
                {
                    No: 629,
                    Id: '11',
                    Doc: 'NA',
                    TestName: 'update data to test',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/2/id',
                    Body: {
                        status: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.status).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 630,
                    Id: '12',
                    TestName: '$group, $push, $addToSet example',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$category_id',
                                book: {
                                    $push: '$name',
                                },
                                validOrNot: {
                                    $addToSet: '$status',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res._id === 56572) {
                                expect(res.validOrNot.length === 2).equal(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 631,
                    Id: '13',
                    Doc: 'NA',
                    TestName: 'revert updated data',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/2/id',
                    Body: {
                        status: 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.status).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 632,
                    Id: '14',
                    TestName: '$indexStats to get index statistics',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $indexStats: {},
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].name).equal('_id_');`,
                    // @formatter:on
                },
                {
                    No: 633,
                    Id: '15',
                    Doc: 'Y',
                    TestName: '$limit',
                    Params: '/aggregate',
                    Body: [
                        {
                            $limit: 2,
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).equal(2);`,
                    // @formatter:on
                },
                {
                    No: 634,
                    Id: '16',
                    TestName: '$listSessions only be run against config.system.sessions',
                    Params: '/aggregate',
                    Body: [
                        {
                            $listSessions: {},
                        },
                    ],
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('$listSessions may only be run against config.system.sessions');`,
                    // @formatter:on
                },
                {
                    No: 635,
                    Id: '17',
                    Doc: 'Y',
                    TestName: '$lookup',
                    Params: '/aggregate',
                    Body: [
                        {
                            $lookup: {
                                from: 'products',
                                localField: 'customer_id',
                                foreignField: 'owner_id',
                                as: 'customer_data',
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            res.customer_data.forEach((cd)=>{
                                expect(cd.owner_id).eql(res.customer_id);
                            });
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 636,
                    Id: '18',
                    Doc: 'Y',
                    TestName: '$match',
                    Params: '/aggregate',
                    Body: [
                        {
                            $match: {
                                first_name: 'JENNIFER',
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equal('JENNIFER');`,
                    // @formatter:on
                },
                {
                    No: 637,
                    Id: '19',
                    Doc: 'Y',
                    TestName: '$redact, $cond, if, then, else, $$DESCEND, $$PRUNE',
                    Params: '/aggregate',
                    Body: [
                        {
                            $redact: {
                                $cond: {
                                    if: {
                                        $eq: [
                                            '$first_name',
                                            'PENELOPE',
                                        ],
                                    },
                                    then: '$$DESCEND',
                                    else: '$$PRUNE',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].first_name).equal('PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 638,
                    Id: '20',
                    Doc: 'Y',
                    TestName: '$replaceRoot, newRoot',
                    Params: '/aggregate',
                    Body: [
                        {
                            $replaceRoot: {
                                newRoot: {
                                    full_name: {
                                        $concat: [
                                            '$first_name',
                                            ' ',
                                            '$last_name',
                                        ],
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            expect(res).to.have.property('full_name');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 639,
                    Id: '21',
                    Doc: 'Y',
                    TestName: '$sample',
                    Params: '/aggregate',
                    Body: [
                        {
                            $sample: {
                                size: 3,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).equal(3);`,
                    // @formatter:on
                },
                {
                    No: 640,
                    Id: '22',
                    Doc: 'Y',
                    TestName: '$skip',
                    Params: '/aggregate',
                    Body: [
                        {
                            $skip: 9,
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).equal(1);`,
                    // @formatter:on
                },
                {
                    No: 641,
                    Id: '23',
                    Doc: 'Y',
                    TestName: '$sort',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $sort: {
                                price: -1,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].price).equal(83578);
                        expect(resp.data[2].price).equal(76424);
                    `,
                    // @formatter:on
                },
                {
                    No: 642,
                    Id: '24',
                    Doc: 'Y',
                    TestName: '$sortByCount, $unwind',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $unwind: '$ages',
                        },
                        {
                            $sortByCount: '$ages',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 643,
                    Id: '25',
                    Doc: 'Y',
                    TestName: '$abs, $subtract',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                delta: {
                                    $abs: {
                                        $subtract: [
                                            '$price',
                                            '$category_id',
                                        ],
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].delta).eql(14385);`,
                    // @formatter:on
                },
                {
                    No: 644,
                    Id: '26',
                    Doc: 'Y',
                    TestName: '$add',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                delta: {
                                    $add: [
                                        '$price',
                                        '$category_id',
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].delta).eql(98759);`,
                    // @formatter:on
                },
                {
                    TestName: 'Test $group 27-28-29',
                },
                {
                    No: 645,
                    Id: '27',
                    Doc: 'NA',
                    TestName: 'update data to test below',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/2/id',
                    Body: {
                        price: 42187.56,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 646,
                    Id: '28',
                    Doc: 'Y',
                    TestName: '$ceil',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                ceilingValue: {
                                    $ceil: '$price',
                                },
                                id: 1,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id ===2) {
                                expect(res.ceilingValue).eql(42188);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 647,
                    Id: '29',
                    Doc: 'Y',
                    TestName: '$floor',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                floorValue: {
                                    $floor: '$price',
                                },
                                id: 1,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id ===2) {
                                expect(res.floorValue).eql(42187);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 648,
                    Id: '30',
                    Doc: 'NA',
                    TestName: 'Revert updated data at 27 test',
                    Collection: 'products',
                    Method: 'put',
                    Params: '/update-by-id/2/id',
                    Body: {
                        price: 42187,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 649,
                    Id: '31',
                    Doc: 'Y',
                    TestName: '$divide',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                pricePercentage: {
                                    $divide: [
                                        '$price',
                                        100,
                                    ],
                                },
                                id: 1,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id ===2) {
                                expect(res.pricePercentage).eql(421.87);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 650,
                    Id: '32',
                    Doc: 'Y',
                    TestName: '$multiply',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                multiplee: {
                                    $multiply: [
                                        '$price',
                                        '$category_id',
                                    ],
                                },
                                id: 1,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id ===2) {
                                expect(res.multiplee).gt(1);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 651,
                    Id: '33',
                    Doc: 'Y',
                    TestName: '$arrayElemAt',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                first: {
                                    $arrayElemAt: [
                                        '$ages',
                                        0,
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].first.age).eql(20);
                        expect(resp.data[1].first.age).eql(5);
                        expect(resp.data[2].first.age).eql(5);
                        expect(resp.data[3].first.age).eql(15);
                    `,
                    // @formatter:on
                },
                {
                    No: 652,
                    Id: '34',
                    Doc: 'Y',
                    TestName: '$filter',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                ages: {
                                    $filter: {
                                        input: '$ages',
                                        as: 'age',
                                        cond: {
                                            $gte: [
                                                '$$age.age',
                                                50,
                                            ],
                                        },
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].ages.length).eql(0);
                        expect(resp.data[1].ages.length).eql(0);
                        expect(resp.data[2].ages.length).eql(0);
                        expect(resp.data[3].ages.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 653,
                    Id: '35',
                    Doc: 'Y',
                    TestName: '$in',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                customer_id: '$customer_id',
                                TravelingHobby: {
                                    $in: [
                                        'traveling',
                                        '$hobbies',
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].TravelingHobby).eql(true);
                        expect(resp.data[1].TravelingHobby).eql(false);
                        expect(resp.data[2].TravelingHobby).eql(false);
                        expect(resp.data[3].TravelingHobby).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 654,
                    Id: '36',
                    Doc: 'Y',
                    TestName: '$indexOfArray',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                customer_id: '$customer_id',
                                index: {
                                    $indexOfArray: [
                                        '$hobbies',
                                        'traveling',
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].index).eql(2);
                        expect(resp.data[1].index).eql(-1);
                        expect(resp.data[2].index).eql(-1);
                        expect(resp.data[3].index).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 655,
                    Id: '37',
                    Doc: 'Y',
                    TestName: '$isArray',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                isHobbyCricket: {
                                    $cond: {
                                        if: {
                                            $isArray: '$hobbies',
                                        },
                                        then: {
                                            $in: [
                                                'traveling',
                                                '$hobbies',
                                            ],
                                        },
                                        else: 'One or more fields is not an array.',
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].isHobbyCricket).eql(true);
                        expect(resp.data[1].isHobbyCricket).eql(false);
                        expect(resp.data[2].isHobbyCricket).eql(false);
                        expect(resp.data[3].isHobbyCricket).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 656,
                    Id: '38',
                    Doc: 'Y',
                    TestName: '$map',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                integerValues: {
                                    $map: {
                                        input: '$distances',
                                        as: 'decimalValue',
                                        in: {
                                            $trunc: '$$decimalValue',
                                        },
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            Number.isInteger(res.integerValues[0]);
                            Number.isInteger(res.integerValues[1]);
                            Number.isInteger(res.integerValues[2]);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 657,
                    Id: '39',
                    TestName: '$range',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                _id: 0,
                                name: 1,
                                priceRange: {
                                    $range: [
                                        15000,
                                        '$price',
                                        20000,
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            expect(res.priceRange[0]).eql(15000);
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 658,
                    Id: '40',
                    Doc: 'Y',
                    TestName: '$reverseArray',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                reverseDistances: {
                                    $reverseArray: '$distances',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].reverseDistances[0]).eql(124.36);
                        expect(resp.data[0].reverseDistances[1]).eql(9.67);
                        expect(resp.data[0].reverseDistances[2]).eql(73.28);
                        expect(resp.data[1].reverseDistances[0]).eql(6.82);
                        expect(resp.data[1].reverseDistances[1]).eql(3.25);
                    `,
                    // @formatter:on
                },
                {
                    No: 659,
                    Id: '41',
                    Doc: 'Y',
                    TestName: '$size',
                    Collection: 'array_operation_tests',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                customer_id: 1,
                                numberOfColors: {
                                    $cond: {
                                        if: {
                                            $isArray: '$hobbies',
                                        },
                                        then: {
                                            $size: '$hobbies',
                                        },
                                        else: 'NA',
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].numberOfColors).eql(4);
                        expect(resp.data[1].numberOfColors).eql(1);
                        expect(resp.data[2].numberOfColors).eql(4);
                        expect(resp.data[3].numberOfColors).eql(3);
                    `,
                    // @formatter:on
                },
                {
                    No: 660,
                    Id: '42',
                    Doc: 'Y',
                    TestName: '$and',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: '$id',
                                result: {
                                    $and: [
                                        {
                                            $gt: [
                                                '$price',
                                                60000,
                                            ],
                                        },
                                        {
                                            $lt: [
                                                '$category_id',
                                                45000,
                                            ],
                                        },
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 11) {
                                expect(res.result).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 661,
                    Id: '43',
                    Doc: 'Y',
                    TestName: '$not',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: '$id',
                                result: {
                                    $not: [
                                        {
                                            $gt: [
                                                '$price',
                                                30000,
                                            ],
                                        },
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 4) {
                                expect(res.result).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 662,
                    Id: '44',
                    Doc: 'Y',
                    TestName: '$or',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: '$id',
                                result: {
                                    $or: [
                                        {
                                            $gt: [
                                                '$price',
                                                60000,
                                            ],
                                        },
                                        {
                                            $lt: [
                                                '$category_id',
                                                1000,
                                            ],
                                        },
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 9) {
                                expect(res.result).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 663,
                    Id: '45',
                    Doc: 'Y',
                    TestName: '$cmp',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                cmpTo42187: {
                                    $cmp: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.cmpTo42187).eql(0);
                            }
                            if (res.id === 4) {
                                expect(res.cmpTo42187).eql(-1);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 664,
                    Id: '46',
                    Doc: 'Y',
                    TestName: '$eq',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                eqTo42187: {
                                    $eq: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.eqTo42187).eql(true);
                            }
                            if (res.id === 4) {
                                expect(res.eqTo42187).eql(false);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 665,
                    Id: '47',
                    Doc: 'Y',
                    TestName: '$gt',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                gtTo42187: {
                                    $gt: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.gtTo42187).eql(false);
                            }
                            if (res.id === 8) {
                                expect(res.gtTo42187).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 666,
                    Id: '48',
                    Doc: 'Y',
                    TestName: '$gte',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                gteTo42187: {
                                    $gte: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.gteTo42187).eql(true);
                            }
                            if (res.id === 4) {
                                expect(res.gteTo42187).eql(false);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 667,
                    Id: '49',
                    Doc: 'Y',
                    TestName: '$lt',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                ltTo42187: {
                                    $lt: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.ltTo42187).eql(false);
                            }
                            if (res.id === 4) {
                                expect(res.ltTo42187).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 668,
                    Id: '50',
                    Doc: 'Y',
                    TestName: '$lte',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                lteTo42187: {
                                    $lte: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.lteTo42187).eql(true);
                            }
                            if (res.id === 8) {
                                expect(res.lteTo42187).eql(false);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 669,
                    Id: '51',
                    Doc: 'Y',
                    TestName: '$ne',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                neTo42187: {
                                    $ne: [
                                        '$price',
                                        42187,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.neTo42187).eql(false);
                            }
                            if (res.id === 4) {
                                expect(res.neTo42187).eql(true);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 670,
                    Id: '52',
                    Doc: 'Y',
                    TestName: '$cond',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                price: 1,
                                discount: {
                                    $cond: {
                                        if: {
                                            $gt: [
                                                '$price',
                                                50000,
                                            ],
                                        },
                                        then: 30,
                                        else: 10,
                                    },
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.discount).eql(10);
                            }
                            if (res.id === 9) {
                                expect(res.discount).eql(30);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 671,
                    Id: '53',
                    Doc: 'Y',
                    TestName: '$ifNull',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                price: 1,
                                shipping: {
                                    $ifNull: [
                                        '$shipping',
                                        null,
                                    ],
                                },
                                _id: 0,
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.shipping.isFreeShipping).to.be.true;
                            }
                            if (res.id === 2) {
                                expect(res.shipping).to.be.null;
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 672,
                    Id: '54',
                    Doc: 'Y',
                    TestName: '$switch',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                priceSummary: {
                                    $switch: {
                                        branches: [
                                            {
                                                case: {
                                                    $eq: [
                                                        '$price',
                                                        50000,
                                                    ],
                                                },
                                                then: 'equals',
                                            },
                                            {
                                                case: {
                                                    $gt: [
                                                        '$price',
                                                        50000,
                                                    ],
                                                },
                                                then: 'greater than',
                                            },
                                            {
                                                case: {
                                                    $lt: [
                                                        '$price',
                                                        50000,
                                                    ],
                                                },
                                                then: 'less than',
                                            },
                                        ],
                                    },
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.priceSummary).eql('less than');
                            }
                            if (res.id === 9) {
                                expect(res.priceSummary).eql('greater than');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 673,
                    Id: '55',
                    Doc: 'Y',
                    TestName: '$concat',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $project: {
                                id: 1,
                                nameDescription: {
                                    $concat: [
                                        '$name',
                                        ' - ',
                                        '$description',
                                    ],
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res.id === 1) {
                                expect(res.nameDescription).eql('Mariam66 - sdf');
                            }
                            if (res.id === 9) {
                                expect(res.nameDescription).eql('Katelyn - Internal');
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 674,
                    Id: '56',
                    TestName: '$max',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$price',
                                maxQuantity: {
                                    $max: '$quantity',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res._id === 42187) {
                                expect(res.maxQuantity).eql(74);
                            }
                            if (res._id === 16047) {
                                expect(res.maxQuantity).eql(69);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 675,
                    Id: '57',
                    TestName: '$min',
                    Collection: 'products',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$price',
                                maxQuantity: {
                                    $min: '$quantity',
                                },
                            },
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                            if (res._id === 42187) {
                                expect(res.maxQuantity).eql(11);
                            }
                            if (res._id === 16047) {
                                expect(res.maxQuantity).eql(69);
                            }
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 676,
                    Id: '58',
                    Doc: 'NA',
                    TestName: '$match give wrong field name',
                    Params: '/aggregate',
                    Body: [
                        {
                            $match: {
                                first_namee: 'JENNIFER',
                            },
                        },
                    ],
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].code).equal(400);
                        expect(resp.errors[0].field).equal('first_namee');
                        expect(resp.errors[0].message).contains("Unable to find property 'first_namee' in schema of");
                        expect(resp.errors[0].type).equal("schemaKeyNotFound");
                    `,
                    // @formatter:on
                },
                {
                    No: 677,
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
                    No: 678,
                    Id: '102',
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
                {
                    No: 679,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Get all array_operation_tests to test above test',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.customer_id).not.to.be.gt(5);
                        });
                        expect(resp.data.length).eql(5);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MYSQL',
            tabSettings: {
                col: 'customers',
                method: 'post',
                ins: 'mysql_8',
            },
            tests: [
                {
                    TestName: 'Aggregation pipelines exist on MongoDB only : a SQL instance must refuse the API instead of answering success with data null.',
                },
                {
                    No: 680,
                    Id: '1',
                    Doc: 'NA',
                    TestName: 'Aggregate on a MySQL table is refused',
                    Params: '/aggregate',
                    Body: [
                        {
                            $group: {
                                _id: '$pincode',
                                count: {
                                    $sum: 1,
                                },
                            },
                        },
                    ],
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals('This API is only supported for mongodb.');`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
