import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'LOGGER LOGS',
    settings: {
        ins: ['mongodb'],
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
                    TestName: 'For ticket 349',
                },
                {
                    No: 3088,
                    Id: '1',
                    TestName: 'Custom API with HTML content type',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1239']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$contentType', "T.EContentType.HTML");
                        body.functionCode = body.functionCode.replace("$output", "return '<html></html>'");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentHtml");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentHtml");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentHtml");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/logsWithContentHtml");
                        expect(resp.data.name).eql("logsWithContentHtml");
                    `,
                    // @formatter:on
                },
                {
                    No: 3089,
                    Id: '2',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/logsWithContentHtml',
                    Headers: {
                        'x-am-fe-request': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).eql("<html></html>");
                        expect(respHeaders['content-type']).eql('text/html');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-logs'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 3090,
                    Id: '3',
                    TestName: 'Get logs for above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-logs'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).contain('log');
                        expect(resp.data).contain(\`"hello": "log"\`);
                        expect(resp.data).contain("log_universe");
                        expect(resp.data).contain('debug');
                        expect(resp.data).contain(\`"hello": "debug"\`);
                        expect(resp.data).contain("debug_universe");
                        expect(resp.data).contain('error');
                        expect(resp.data).contain(\`"hello": "error"\`);
                        expect(resp.data).contain("error_universe");
                        expect(resp.data).contain('info');
                        expect(resp.data).contain(\`"hello": "info"\`);
                        expect(resp.data).contain("info_universe");
                        expect(resp.data).contain('warn');
                        expect(resp.data).contain(\`"hello": "warn"\`);
                        expect(resp.data).contain("warn_universe");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id-logs'];`,
                    // @formatter:on
                },
                {
                    No: 3091,
                    Id: '4',
                    TestName: 'Custom API with JSON content type',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1239']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$contentType', "T.EContentType.JSON");
                        body.functionCode = body.functionCode.replace("$output", "return {hello:'world'}");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentJson");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentJson");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentJson");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/logsWithContentJson");
                        expect(resp.data.name).eql("logsWithContentJson");
                    `,
                    // @formatter:on
                },
                {
                    No: 6500,
                    Id: '4xxxxx',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/logsWithContentJson',
                    Headers: {
                        'x-am-fe-request': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.hello).eql('world');
                        expect(respHeaders['content-type']).eql("application/json; charset=utf-8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-logs'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 6501,
                    Id: '4xxxx',
                    TestName: 'Get logs for above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-logs'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).contain('log');
                        expect(resp.data).contain(\`"hello": "log"\`);
                        expect(resp.data).contain("log_universe");
                        expect(resp.data).contain('debug');
                        expect(resp.data).contain(\`"hello": "debug"\`);
                        expect(resp.data).contain("debug_universe");
                        expect(resp.data).contain('error');
                        expect(resp.data).contain(\`"hello": "error"\`);
                        expect(resp.data).contain("error_universe");
                        expect(resp.data).contain('info');
                        expect(resp.data).contain(\`"hello": "info"\`);
                        expect(resp.data).contain("info_universe");
                        expect(resp.data).contain('warn');
                        expect(resp.data).contain(\`"hello": "warn"\`);
                        expect(resp.data).contain("warn_universe");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id-logs'];`,
                    // @formatter:on
                },
                {
                    No: 6502,
                    Id: '4xxx',
                    TestName: 'Custom API with OCTET_STREAM content type',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1239']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$contentType', "T.EContentType.OCTET_STREAM");
                        body.functionCode = body.functionCode.replace("$output", "return 'world'");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentOctetStream");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentOctetStream");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentOctetStream");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/logsWithContentOctetStream");
                        expect(resp.data.name).eql("logsWithContentOctetStream");
                    `,
                    // @formatter:on
                },
                {
                    No: 6503,
                    Id: '4xx',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/logsWithContentOctetStream',
                    Headers: {
                        'x-am-fe-request': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                                expect(respHeaders['content-type']).eql('application/octet-stream');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-logs'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 6504,
                    Id: '4x',
                    TestName: 'Get logs for above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-logs'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).contain('log');
                        expect(resp.data).contain(\`"hello": "log"\`);
                        expect(resp.data).contain("log_universe");
                        expect(resp.data).contain('debug');
                        expect(resp.data).contain(\`"hello": "debug"\`);
                        expect(resp.data).contain("debug_universe");
                        expect(resp.data).contain('error');
                        expect(resp.data).contain(\`"hello": "error"\`);
                        expect(resp.data).contain("error_universe");
                        expect(resp.data).contain('info');
                        expect(resp.data).contain(\`"hello": "info"\`);
                        expect(resp.data).contain("info_universe");
                        expect(resp.data).contain('warn');
                        expect(resp.data).contain(\`"hello": "warn"\`);
                        expect(resp.data).contain("warn_universe");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id-logs'];`,
                    // @formatter:on
                },
                {
                    No: 3092,
                    Id: '10',
                    TestName: 'Custom API with TEXT content type',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1239']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('$contentType', "T.EContentType.TEXT");
                        body.functionCode = body.functionCode.replace("$output", "return 'world'");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentText");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentText");
                        body.functionBasicInfo = body.functionBasicInfo.replace('$customApiName', "logsWithContentText");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/logsWithContentText");
                        expect(resp.data.name).eql("logsWithContentText");
                    `,
                    // @formatter:on
                },
                {
                    No: 3093,
                    Id: '11',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/logsWithContentText',
                    Headers: {
                        'x-am-fe-request': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp).eql("world");
                        expect(respHeaders['content-type']).eql('text/plain');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-logs'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 3094,
                    Id: '12',
                    TestName: 'Get logs for above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-logs'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data).contain('log');
                        expect(resp.data).contain(\`"hello": "log"\`);
                        expect(resp.data).contain("log_universe");
                        expect(resp.data).contain('debug');
                        expect(resp.data).contain(\`"hello": "debug"\`);
                        expect(resp.data).contain("debug_universe");
                        expect(resp.data).contain('error');
                        expect(resp.data).contain(\`"hello": "error"\`);
                        expect(resp.data).contain("error_universe");
                        expect(resp.data).contain('info');
                        expect(resp.data).contain(\`"hello": "info"\`);
                        expect(resp.data).contain("info_universe");
                        expect(resp.data).contain('warn');
                        expect(resp.data).contain(\`"hello": "warn"\`);
                        expect(resp.data).contain("warn_universe");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id-logs'];`,
                    // @formatter:on
                },
                {
                    TestName: '13,14,15 For ticket 366',
                },
                {
                    No: 3095,
                    Id: '13',
                    TestName: 'call external API, with logs',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3010']();`,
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
                        expect(resp.data.path).eql("/callExternalApiWithLogs");
                        expect(resp.data.name).eql("callExternalApiWithLogs");
                    `,
                    // @formatter:on
                },
                {
                    No: 3096,
                    Id: '14',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/callExternalApiWithLogs',
                    Headers: {
                        'x-am-fe-request': true,
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getData.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['request-id-logs'] = respHeaders['x-am-request-id'];`,
                    // @formatter:on
                },
                {
                    No: 3097,
                    Id: '15',
                    TestName: 'Get logs for above API',
                    Url: '/sites/types/get-api-logs',
                    Body: {
                        requestId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.requestId = this.temp['request-id-logs'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['request-id-logs'];`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'get',
            },
            tests: [],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [],
        },
    ],
};

export default data;
