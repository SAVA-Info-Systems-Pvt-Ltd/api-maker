import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'CALL EXTERNAL API',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'get',
                ins: ['mongodb'],
            },
            tests: [
                {
                    No: 791,
                    Id: '1',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1154']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/eta");
                        expect(resp.data.name).eql("eta");
                    `,
                    // @formatter:on
                },
                {
                    No: 792,
                    Id: '2',
                    TestName: 'Save new custom API with timeout of 2 seconds',
                    Url: '/sites/functions',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/timeout");
                        expect(resp.data.name).eql("timeout");
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 793,
                    Id: '1',
                    TestName: 'Get token system api',
                    Url: '/system-api/$admin_path/token',
                    Method: 'post',
                    Body: {
                        u: 'testApiUser',
                        p: '12345',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token).contains("eyJhbG");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['token_1'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 794,
                    Id: '2',
                    TestName: 'simply get api call from system-api',
                    Url: '/system-api/$admin_path/call-external-api',
                    Method: 'post',
                    Body: {
                        method: 'POST',
                        body: {},
                        url: '',
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.url = this.getUrlForCustomAPI('/eta');
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.headers['x-am-authorization'] = this.temp['token_1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.body.data.hello).eql("This is response from public custom API of AM.");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['token_1'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 795,
                    Id: '1',
                    TestName: 'Give method name wrong',
                    Url: '/system-api/test/call-external-api',
                    Method: 'post',
                    Body: {
                        method: 'gee',
                        url: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.url = this.getUrlForCustomAPI('/eta');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Invalid value for method");`,
                    // @formatter:on
                },
                {
                    No: 796,
                    Id: '2',
                    TestName: 'do not send \'url\' in body',
                    Url: '/system-api/test/call-external-api',
                    Method: 'post',
                    Body: {
                        method: 'GET',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals('Please provide url as string.');`,
                    // @formatter:on
                },
                {
                    No: 6482,
                    Id: '2x',
                    TestName: 'timeout exceed',
                    Url: '/system-api/test/call-external-api',
                    Method: 'post',
                    Body: {
                        method: 'POST',
                        url: '',
                        timeout: 50,
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.url = this.getUrlForCustomAPI('/timeout');
                        body.headers = { 'x-am-authorization': ST.g.token };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).equals('timeout of 50ms exceeded');

                    `,
                    // @formatter:on
                },
                {
                    No: 797,
                    Id: '4',
                    TestName: 'Get token system api',
                    Url: '/system-api/$admin_path/token',
                    Method: 'post',
                    Body: {
                        u: 'testApiUser',
                        p: '12345',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.token).contains("eyJhbG");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['token_1'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 798,
                    Id: '5',
                    TestName: 'do not send \'body\' in the POST method, BODY is not required in POST method',
                    Url: '/system-api/test/call-external-api',
                    Method: 'post',
                    Body: {
                        method: 'POST',
                        url: '',
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.url = this.getUrlForCustomAPI('/eta');
                        body.headers['x-am-authorization'] = this.temp['token_1'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.body.success).true;
                        expect(resp.data.body.data.hello).eql("This is response from public custom API of AM.");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['token_1'];`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
