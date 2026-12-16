import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'VERSION APIS',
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
                    TestName: '1,2,3,4,5 test cases for ticket 272',
                },
                {
                    No: 2186,
                    Id: '1',
                    TestName: 'Create custom API with versions',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1147']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('customApiVersionTest');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom_api_id_3'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2187,
                    Id: '2',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/customApiVersionTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('Jigar');`,
                    // @formatter:on
                },
                {
                    No: 2188,
                    Id: '3',
                    TestName: 'Delete active version from above custom api',
                    Url: '/sites/functions/$custom_api_id?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1148']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$custom_api_id', this.temp['custom_api_id_3']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.key('_id');`,
                    // @formatter:on
                },
                {
                    No: 2189,
                    Id: '4',
                    TestName: 'Get above custom api to check active version',
                    Url: '/sites/functions/$custom_api_id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$custom_api_id', this.temp['custom_api_id_3']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.versions.forEach((ele) => {
                            if (ele.name === 'Original') expect(ele.isActive).true;
                            else expect(ele.isActive).false;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 2190,
                    Id: '5',
                    TestName: 'Use above custom API so we use Original version of API',
                    Url: '/custom-api/$admin_path/customApiVersionTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('world');`,
                    // @formatter:on
                },
                {
                    TestName: '6,7,8,9 test cases for scheduler active version delete feature',
                },
                {
                    No: 2191,
                    Id: '6',
                    TestName: 'Save Scheduler with versions',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1149']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("schedulerVersionTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schedulerVersionTest'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2192,
                    Id: '7',
                    TestName: 'Get above Scheduler to active version',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path',this.temp['schedulerVersionTest']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.versions.forEach((ele) => {
                            if (ele.name === '1.0.2') expect(ele.isActive).true;
                            else expect(ele.isActive).false;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 2193,
                    Id: '8',
                    TestName: 'Update above Scheduler and remove active version',
                    Url: '/sites/schedulers/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1150']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body._id = this.temp['schedulerVersionTest'];
                        finalUrl = finalUrl.replace('$admin_path',this.temp['schedulerVersionTest']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.key('_id');`,
                    // @formatter:on
                },
                {
                    No: 2194,
                    Id: '9',
                    TestName: 'Get above Scheduler to check active version',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path',this.temp['schedulerVersionTest']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.versions.forEach((ele) => {
                            if (ele.name === 'Original') expect(ele.isActive).true;
                            else expect(ele.isActive).false;
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Utility class version testing',
                },
                {
                    No: 2195,
                    Id: '10',
                    TestName: 'Save new Utility class with versions',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1151']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("UtilityClassVersionTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['utility_common_10'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 2196,
                    Id: '10A',
                    TestName: 'Hit sleepTime custom API',
                    Url: '/custom-api/$admin_path/sleepTime?sleep=1',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 2197,
                    Id: '11',
                    TestName: 'Create custom API to use above utility class',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1152']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('utilityClassVersionTestCustomApi');`,
                    // @formatter:on
                },
                {
                    No: 2198,
                    Id: '12',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/utilityClassVersionTestCustomApi',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('Jigar');`,
                    // @formatter:on
                },
                {
                    No: 2199,
                    Id: '13',
                    TestName: 'Update Utility class, remove active version',
                    Url: '/sites/utility-classes/$admin_path?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1153']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path',this.temp['utility_common_10']);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.have.key('_id');`,
                    // @formatter:on
                },
                {
                    No: 2200,
                    Id: '14',
                    TestName: 'Get above Utility class',
                    Url: '/sites/utility-classes/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['utility_common_10']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.versions.forEach((ele) => {
                            if (ele.name === 'Original') expect(ele.isActive).true;
                            else expect(ele.isActive).false;
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 2201,
                    Id: '14A',
                    TestName: 'Hit sleepTime custom API',
                    Url: '/custom-api/$admin_path/sleepTime?sleep=1',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 2202,
                    Id: '15',
                    TestName: 'Call again above custom API \'utilityClassVersionTestCustomApi\'',
                    Url: '/custom-api/$admin_path/utilityClassVersionTestCustomApi',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.hello).eql('Mayur');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['utility_common_10'];`,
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
