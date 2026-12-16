import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'PUT REPLACE',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
        col: 'customers',
        method: 'put',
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
                    No: 363,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Update by id with select fields in return',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144162',
                    QueryParams: {
                        select: 'first_name',
                    },
                    Body: {
                        customer_id: 1,
                        first_name: 'Rex',
                        last_name: 'Nestor',
                        phone: '9768329235',
                        pincode: '879654',
                        shipping_id: 4,
                        last_update: '2021-05-28T06:00:17.089Z',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('Rex');
                        expect(Object.keys(resp.data).length).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 364,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Replace with custom primaryKey',
                    Params: '/replace-by-id/3/customer_id',
                    Body: {
                        customer_id: 3,
                        first_name: 'Alessandro',
                        last_name: 'Ross',
                        pincode: '879655',
                        shipping_id: 2,
                        last_update: '2021-07-21T10:27:42.352Z',
                        phone: '9323673003',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('Alessandro');
                        expect(resp.data.last_name).equals('Ross');
                        expect(resp.data.phone).equals(9323673003);
                    `,
                    // @formatter:on
                },
                {
                    No: 365,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'update with given required fields only',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144162',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('Garrisonerw');
                        expect(resp.data.last_name).equals('Jaclyn');
                        expect(resp.data.customer_id).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 366,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Select and Deep',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144162',
                    QueryParams: {
                        select: '-phone,-pincode,-last_update',
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                    },
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('Garrisonerw');
                        expect(resp.data.last_name).equals('Jaclyn');
                        expect(resp.data.customer_id.owner_id).equals(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 367,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Select and Deep & upsert=true',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144173',
                    QueryParams: {
                        select: '-phone,-pincode,-last_update',
                        deep: [
                            {
                                s_key: 'customer_id',
                                t_col: 'products',
                                t_key: 'owner_id',
                            },
                        ],
                        upsert: true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.phone = 40005824146;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('Garrisonerw');
                        expect(resp.data.last_name).equals('Jaclyn');
                        expect(resp.data.customer_id.owner_id).equals(2);
                        expect(resp.data._id).equals("60ae24c8c37cd955cc144173");
                    `,
                    // @formatter:on
                },
                {
                    No: 368,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'Return original TRUE, it return data before changed',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144173',
                    QueryParams: {
                        returnDocument: 'before',
                    },
                    Body: {
                        first_name: 'Bhavesh',
                        last_name: 'Jaclyn',
                        customer_id: 2,
                        phone: 8974563200,
                        last_update: '2006-02-15T04:34:33.827Z',
                        pincode: 100050,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).equals('Garrisonerw');`,
                    // @formatter:on
                },
                {
                    No: 369,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Revert updation of 1 number test',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144162',
                    Body: {
                        customer_id: 1,
                        first_name: 'PENELOPE',
                        last_name: 'GUINESS',
                        phone: 123456789,
                        last_update: '2006-02-15T04:34:33.827Z',
                        pincode: 100050,
                        shipping_id: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 370,
                    Id: '102',
                    Doc: 'NA',
                    TestName: 'Revert updation of 2 number test',
                    Params: '/replace-by-id/3/customer_id',
                    Body: {
                        customer_id: 3,
                        first_name: 'ED',
                        last_name: 'CHASE',
                        phone: 2123456789,
                        last_update: '2006-02-15T04:34:33.827Z',
                        pincode: 222222,
                        shipping_id: 3,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 371,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Revert of 5 number test',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            _id: '60ae24c8c37cd955cc144173',
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 372,
                    Id: '104',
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
                    No: 373,
                    Id: '105',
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
                    No: 6478,
                    Id: '0x',
                    TestName: 'Update by id with select',
                    Params: '/replace-by-id/60ae24c8c37cd955cc144162',
                    QueryParams: {
                        select: 'first_name',
                    },
                    Body: {
                        _id: '60ae24c8c37cd955cc144162',
                        customer_id: 1,
                        first_name: 'PENELOPE',
                        last_name: 'GUINESS',
                        phone: 123456789,
                        pincode: 100050,
                        shipping_id: 1,
                        last_update: '2006-02-15T04:34:33.827Z',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).equals('PENELOPE');
                        expect(Object.keys(resp.data).length).equals(2);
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
                    No: 374,
                    Id: '1',
                    TestName: 'Do not send ID',
                    Params: '/replace-by-id/',
                    Body: {
                        customer_id: 1,
                        first_name: 'Rex',
                        last_name: 'Nestor',
                        phone: '9768329235',
                        pincode: '879654',
                        shipping_id: 4,
                        last_update: '2021-05-28T06:00:17.089Z',
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('Please provide id param value');`,
                    // @formatter:on
                },
                {
                    No: 375,
                    Id: '2',
                    TestName: 'Do not send all required fields',
                    Params: '/replace-by-id/2/customer_id',
                    Body: {
                        last_name: 'Armani',
                        last_update: '2021-07-21T13:46:31.052Z',
                        phone: '991157900472',
                    },
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].type).equals("required");
                        expect(resp.errors[0].field).equals("first_name");
                    `,
                    // @formatter:on
                },
                {
                    No: 376,
                    Id: '3',
                    TestName: 'Do not give the body',
                    Params: '/replace-by-id/2/customer_id',
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain("Please provide update/replace fields in request body");`,
                    // @formatter:on
                },
                {
                    No: 377,
                    Id: '4',
                    TestName: 'Give an array in Body',
                    Params: '/replace-by-id/2/customer_id',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1012']();`,
                    // @formatter:on
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contain('must be object');`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
