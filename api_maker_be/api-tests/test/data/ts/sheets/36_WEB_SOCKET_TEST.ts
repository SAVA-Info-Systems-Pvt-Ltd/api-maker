import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'WEB SOCKET TEST',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'INSTANCES',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 3160,
                    Id: '1',
                    TestName: 'Get All',
                    StatusCode: 200,
                },
                {
                    No: 3161,
                    Id: '2',
                    TestName: 'Get By Id',
                    Params: '/get-by-id/100050/pincode',
                    StatusCode: 200,
                },
                {
                    No: 3162,
                    Id: '3',
                    TestName: 'Save new customer',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'Darling',
                        last_name: 'Erwin',
                        phone: '9073470354',
                        last_update: '2022-07-18T11:38:29.521Z',
                        pincode: 91266,
                        shipping_id: 44256,
                    },
                    StatusCode: 201,
                },
                {
                    No: 3163,
                    Id: '4',
                    TestName: 'Update above customer',
                    Method: 'put',
                    Params: '/update-by-id/Darling/first_name',
                    Body: {
                        last_name: 'Bond',
                    },
                    StatusCode: 200,
                },
                {
                    No: 3164,
                    Id: '5',
                    TestName: 'Delete above customer',
                    Method: 'delete',
                    Params: '/Darling/first_name',
                    StatusCode: 200,
                },
            ],
        },
        {
            id: 'OTHER',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 3165,
                    Id: '1',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3031']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('testWs');`,
                    // @formatter:on
                },
                {
                    No: 3166,
                    Id: '2',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/testWs',
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
