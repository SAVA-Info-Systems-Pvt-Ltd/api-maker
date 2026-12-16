import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'TEST CASES FEATURE',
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
                    TestName: 'For ticket 442',
                },
                {
                    No: 3168,
                    Id: '1',
                    TestName: 'Add new test cases for custom API',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['TC_CUSTOM_API_1_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3169,
                    Id: '2',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['TC_CUSTOM_API_1_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].testCasePass).eql(true);
                        for (let item of resp.data[0].smallTestCases) {
                            if (item.name === "TC_1") expect(item.testCasePass).eql(true);
                            if (item.name === "TC_2") expect(item.testCasePass).eql(true);
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['TC_CUSTOM_API_1_id'];`,
                    // @formatter:on
                },
                // Commented: utility class tests depend on 'OneUtility' created via store APIs installation (StoreSitesApiService.addOneUtilityClass*).
                /*
                {
                    Id: '3',
                    TestName: 'Add new test cases for utility class',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['TC_UTILITY_CLASS_1_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    Id: '4',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['TC_UTILITY_CLASS_1_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].testCasePass).eql(true);
                        for (let item of resp.data[0].smallTestCases) {
                            if (item.name === "TC_UC_Save") expect(item.testCasePass).eql(true);
                            if (item.name === "TC_UC_Delete") expect(item.testCasePass).eql(true);
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['TC_UTILITY_CLASS_1_id'];`,
                    // @formatter:on
                },
                {
                    Id: '5',
                    TestName: 'Add new test cases for utility class',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['TC_UTILITY_CLASS_2_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    Id: '6',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['TC_UTILITY_CLASS_2_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].testCasePass).eql(true);
                        for (let item of resp.data[0].smallTestCases) {
                            if (item.name === "TC_UC_Save") expect(item.testCasePass).eql(true);
                            if (item.name === "TC_UC_Delete") expect(item.testCasePass).eql(true);
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['TC_UTILITY_CLASS_2_id'];`,
                    // @formatter:on
                },
                */
                {
                    No: 3170,
                    Id: '7',
                    TestName: 'Add new test cases with multiple mocks',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['TC_MULTI_MOCK_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3171,
                    Id: '8',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['TC_MULTI_MOCK_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].smallTestCases[0].testCasePass).eql(true);
                        expect(resp.data[0].testCasePass).eql(true);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['TC_MULTI_MOCK_id'];`,
                    // @formatter:on
                },
                {
                    No: 3172,
                    Id: '9',
                    TestName: 'Add new test cases with error',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ERROR_CHECK_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3173,
                    Id: '10',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['ERROR_CHECK_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].smallTestCases[0].testCasePass).eql(false);
                        expect(resp.data[0].smallTestCases[0].message).eql('Please provide instance value in sys.db.schema.getAll.');
                        expect(resp.data[0].testCasePass).eql(false);

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['ERROR_CHECK_id'];`,
                    // @formatter:on
                },
                {
                    No: 3174,
                    Id: '11',
                    TestName: 'Add new test cases with Multiple same mocks',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4067']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['MULTI_SAME_MOCKS_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3175,
                    Id: '12',
                    TestName: 'Test above test_cases',
                    Url: '/sites/am-test-cases/$admin_path/test-all-selected-test-cases',
                    Body: [],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.push(this.temp['MULTI_SAME_MOCKS_id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].smallTestCases[0].testCasePass).eql(true);
                        expect(resp.data[0].testCasePass).eql(true);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['MULTI_SAME_MOCKS_id'];`,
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
