import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'ARRAY OPERATIONS TEST',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'array_operation_tests',
                method: 'put',
            },
            tests: [
                {
                    No: 799,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Operation: PUSH, dataToPush',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 1,
                        },
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: [
                                    {
                                        age: 2,
                                        birth_year: 1989,
                                    },
                                ],
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages).to.deep.include({ age: 2, birth_year: 1989 });`,
                    // @formatter:on
                },
                {
                    No: 800,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Operation: pull, queryToRemove',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 1,
                        },
                        operations: [
                            {
                                operation: 'pull',
                                path: 'ages',
                                queryToRemove: {
                                    age: 2,
                                    birth_year: 1989,
                                },
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages).to.deep.not.include({ age: 2, birth_year: 1989 });`,
                    // @formatter:on
                },
                {
                    No: 801,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Operation: pullAll, dataToPull',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 1,
                        },
                        operations: [
                            {
                                operation: 'pullAll',
                                path: 'ages',
                                dataToPull: [
                                    {
                                        age: 2,
                                        birth_year: 1989,
                                    },
                                ],
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages).to.deep.not.include({age:2, birth_year:1989});`,
                    // @formatter:on
                },
                {
                    No: 802,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'PUSH in all objects',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: [
                                    {
                                        age: 2,
                                        birth_year: 1989,
                                    },
                                ],
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data[0].length-1; i<l; i++){
                            expect(resp.data[0][i].ages).to.deep.include({ age: 2, birth_year: 1989 });
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 803,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'PULL from all objects',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'pullAll',
                                path: 'ages',
                                dataToPull: [
                                    {
                                        age: 2,
                                        birth_year: 1989,
                                    },
                                ],
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let length = 0;
                        for(let i=0, l=resp.data[0].length-1; i<l; i++){
                            expect(resp.data[0][i].ages).to.deep.not.include({ age: 2, birth_year:1989 });
                        };
                    `,
                    // @formatter:on
                },
                {
                    No: 804,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'addToSet',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'addToSet',
                                path: 'ages',
                                dataToPush: {
                                    age: 2,
                                    birth_year: 1989,
                                },
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr = resp.data[0];
                        for (let item of arr) {
                            let ages = item.ages;
                            let foundCount = 0;
                            for (let age of ages) {
                                if (age.age === 2 && age.birth_year === 1989) foundCount++;
                            }
                            expect(foundCount).equals(1);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 805,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Two operation PUSH-PULL',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: {
                                    age: 2,
                                    birth_year: 1989,
                                },
                            },
                            {
                                operation: 'pull',
                                path: 'ages',
                                queryToRemove: {
                                    age: 2,
                                    birth_year: 1989,
                                },
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        let arr2 = resp.data[1];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.include({ age: 2, birth_year: 1989 });
                        }
                        for (let item of arr2) {
                            expect(item.ages).to.deep.not.include({ age: 2, birth_year: 1989 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 806,
                    Id: '8',
                    Doc: 'Y',
                    TestName: '$and use in operations',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 2,
                        },
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: {
                                    age: 4,
                                    birth_year: 3112,
                                },
                            },
                            {
                                operation: 'pull',
                                path: 'ages',
                                queryToRemove: {
                                    $or: [
                                        {
                                            age: {
                                                $gte: 3,
                                            },
                                        },
                                        {
                                            birth_year: 7889,
                                        },
                                    ],
                                },
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        let arr2 = resp.data[1];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.include({ age: 4, birth_year: 3112 });
                        }
                        for (let item of arr2) {
                            expect(item.ages).to.deep.not.include({ age: 3, birth_year: 1989 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 807,
                    Id: '9',
                    Doc: 'Y',
                    TestName: '$or use in operations',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 3,
                        },
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: {
                                    age: 4,
                                    birth_year: 3112,
                                },
                            },
                            {
                                operation: 'pull',
                                path: 'ages',
                                queryToRemove: {
                                    $and: [
                                        {
                                            age: {
                                                $gte: 3,
                                            },
                                        },
                                        {
                                            birth_year: 7889,
                                        },
                                    ],
                                },
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        let arr2 = resp.data[1];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.include({ age: 4, birth_year: 3112 });
                        }
                        for (let item of arr2) {
                            expect(item.ages).to.deep.include({ age: 4, birth_year: 3112 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 808,
                    Id: '10',
                    Doc: 'Y',
                    TestName: 'String -> Number, dataToPush',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'push',
                                path: 'ages',
                                dataToPush: [
                                    {
                                        age: '2',
                                        birth_year: '1989',
                                    },
                                ],
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.include({ age: 2, birth_year: 1989 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 809,
                    Id: '11',
                    Doc: 'Y',
                    TestName: 'String -> Number, queryToRemove',
                    Params: '/array-operations',
                    Body: {
                        find: {
                            customer_id: 1,
                        },
                        operations: [
                            {
                                operation: 'pull',
                                path: 'ages',
                                queryToRemove: {
                                    age: '2',
                                    birth_year: '1989',
                                },
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.not.include({ age: 2, birth_year: 1989 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 810,
                    Id: '12',
                    Doc: 'Y',
                    TestName: 'String -> Number, dataToPull',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'pullAll',
                                path: 'ages',
                                dataToPull: [
                                    {
                                        age: '2',
                                        birth_year: '1989',
                                    },
                                ],
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        for (let item of arr1) {
                            expect(item.ages).to.deep.not.include({ age: 2, birth_year: 1989 });
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 811,
                    Id: '13',
                    Doc: 'Y',
                    TestName: 'String -> Number, addToSet',
                    Params: '/array-operations',
                    Body: {
                        find: {},
                        operations: [
                            {
                                operation: 'addToSet',
                                path: 'ages',
                                dataToPush: {
                                    age: '2',
                                    birth_year: '1989',
                                },
                            },
                        ],
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr = resp.data[0];

                        for (let item of arr) {
                            let ages = item.ages;
                            let foundCount = 0;
                            for (let age of ages) {
                                if (age.age === 2 && age.birth_year === 1989) foundCount++;
                            }
                            expect(foundCount).equals(1);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 812,
                    Id: '14',
                    TestName: 'use dataToSet, select',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1243']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr1 = resp.data[0];
                        let count = 0;
                        for (let item of arr1) {
                            for (let abc of item.ages) {
                                if (abc.age === 4) {
                                    expect(abc.birth_year).eql(1890);
                                    count = 1;
                                }
                            }
                        }
                        expect(count).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 813,
                    Id: '14A',
                    TestName: 'use dataToSet, select with upsert operation: set',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1244']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 814,
                    Id: '14B',
                    TestName: 'Check the above changes',
                    Collection: 'array_operation_tests',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let ddata = _.find(resp.data, o=>o.customer_id===5);
                        expect((_.find(ddata.ages, o=>o.age===4566)).birth_year).eql(1999);
                        expect((_.find(ddata.ages, o=>o.age===4566)).birth_date).eql(29);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '15 for ticket 453',
                },
                {
                    No: 815,
                    Id: '15',
                    Doc: 'Y',
                    TestName: 'queryToRemove support object, string, number',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4035']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0][0].hobbies).to.not.include('traveling');
                        expect(resp.data[1][0].distances).to.not.include(9.67);
                    `,
                    // @formatter:on
                },
                {
                    No: 816,
                    Id: '16',
                    Doc: 'NA',
                    TestName: 'Push data to check below POP operation',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4040']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 817,
                    Id: '17',
                    Doc: 'Y',
                    TestName: 'Do POP operations with direction:1',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].path = "ages";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages).to.not.include({ age: 501, birth_year: 2000 });`,
                    // @formatter:on
                },
                {
                    No: 818,
                    Id: '18',
                    Doc: 'Y',
                    TestName: 'Do POP operations with direction: -1',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.operations[0].path = "ages";
                        body.operations[0].direction = -1;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages[0].age).to.not.eql(20);`,
                    // @formatter:on
                },
                {
                    No: 819,
                    Id: '19',
                    Doc: 'Y',
                    TestName: 'If country not available it will save new country and get _id of it and save in ages',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4041']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data[0][0].ages, o=>o.age === 555 && o.birth_year === 666)).country_id).not.eql('');`,
                    // @formatter:on
                },
                {
                    No: 820,
                    Id: '20',
                    Doc: 'NA',
                    TestName: 'Get added country above',
                    Url: '/schema/test/mongodb/inventory/countries',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.id === 309)).country_name).eql("COLOMBO");`,
                    // @formatter:on
                },
                {
                    TestName: '21 for ticket 454',
                },
                {
                    No: 821,
                    Id: '21',
                    Doc: 'Y',
                    TestName: '"hobbies" field is array of string. Here we try to save object in that. It will convert object in to string and saved.',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4042']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0][0].hobbies).to.include('{"age":999,"birth_year":2500}');
                        expect(resp.data[0][0].hobbies).to.include('4896');
                        expect(resp.data[0][0].hobbies).to.include('["data_type"]');
                        expect(resp.data[0][0].hobbies).to.include('true');
                        expect(resp.data[0][0].hobbies).to.include('45.55');
                    `,
                    // @formatter:on
                },
                {
                    TestName: '22 to 26 for ticket 707',
                },
                {
                    No: 822,
                    Id: '22',
                    TestName: 'Use \'position\' to save data at exact position in the array',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0][0].ages[1].age).eql(90);
                        expect(resp.data[0][0].ages[1].birth_year).eql(1961);
                        expect(resp.data[0][0].ages[1].country_id).eql('JORDAN');
                        expect(resp.data[1][0].hobbies[0]).eql('Tracking');
                    `,
                    // @formatter:on
                },
                {
                    No: 823,
                    Id: '23',
                    TestName: 'Use \'sort\' to get response in sort, while push data',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let arr = [];
                        for (let item of resp.data[0][0].ages) {arr.push(item.age);}
                        let second;
                        for(let first=0; first < arr.length; first++) {
                            second = first + 1;
                            expect(arr[second] - arr[first] < 0).to.be.false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 824,
                    Id: '24',
                    TestName: 'Use \'slice : 5\' it will keep only five elements from start and remove all other elements from the array, while push data',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7046']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages.length).eql(5);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['last_ele'] = resp.data[0][0].ages[4];`,
                    // @formatter:on
                },
                {
                    No: 825,
                    Id: '25',
                    TestName: 'Use \'slice : -1\' it will remove last elements from the array, while push data',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7047']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data[0][0].ages, o=>o === this.temp['last_ele'])).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 826,
                    Id: '26',
                    TestName: 'Use \'slice : 0\' it will remove all elements from the array, while push data',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0][0].ages.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 827,
                    Id: '101',
                    TestName: 'delete all abve data of array_operation_tests',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            _id: {
                                $ne: 3,
                            },
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 828,
                    Id: '102',
                    TestName: 'Add data in above table',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1024']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    No: 829,
                    Id: '103',
                    TestName: 'Get all above table',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(5);`,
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
                    No: 830,
                    Id: '1',
                    TestName: 'Try to push array in \'address\' field which has type string',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4036']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'address' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 831,
                    Id: '2',
                    TestName: 'Try to addToSet array in \'address\' field which has type string',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4036']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].operation="addToSet";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'address' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 832,
                    Id: '3',
                    TestName: 'Try to pull array from \'address\' field which has type string',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4037']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'address' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 833,
                    Id: '4',
                    TestName: 'Try to pullAll array from \'address\' field which has type string',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4038']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'address' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 834,
                    Id: '5',
                    TestName: 'Try to pop array from \'address\' field which has type string',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4039']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'address' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 835,
                    Id: '6',
                    TestName: 'Try to push in field which is not available in the schema',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4036']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].path = "pincode";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'pincode' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 836,
                    Id: '7',
                    TestName: 'Try to addToSet in field which is not available in the schema',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4036']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.operations[0].path = "pincode";
                        body.operations[0].operation="addToSet";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'pincode' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 837,
                    Id: '8',
                    TestName: 'Try to pull from field which is not available in the schema',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4037']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].path = "pincode";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'pincode' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 838,
                    Id: '9',
                    TestName: 'Try to pullAll from field which is not available in the schema',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4038']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].path = "pincode";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'pincode' should be array in schema.");`,
                    // @formatter:on
                },
                {
                    No: 839,
                    Id: '10',
                    TestName: 'Try to pop from field which is not available in the schema',
                    Params: '/array-operations',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4039']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.operations[0].path = "pincode";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Type of 'pincode' should be array in schema.");`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
