import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'GIT TESTS',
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
                    TestName: 'For ticket 403 & 339',
                },
                {
                    No: 5907,
                    Id: '1',
                    TestName: 'Get test user',
                    Url: '/sites/users/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        await ST.ML.m.GitServerTestUtils.connect(ST.g.adminUser, ST.g.adminUserJohn, ST.g.devAccountDanny, ST.g.devAccountKevin);
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id.toString());
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['user_data'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 5908,
                    Id: '2',
                    TestName: 'The account has the repository : what is kept of its address is encrypted',
                    Url: '/sites/users/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id.toString());`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.gitUrlWithCredentials).to.be.a('string').and.not.empty;
                        expect(resp.data.gitUrlWithCredentials).not.to.contain('tests:tests');
                    `,
                    // @formatter:on
                },
                {
                    No: 5909,
                    Id: '3',
                    TestName: 'Get all branches',
                    Url: '/sites/git/$admin_path/get-git-branch-list',
                    Body: {
                        takeFresh: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if (item.name === "master") this.temp['branch_dev'] = item;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 5910,
                    Id: '4',
                    TestName: 'Create new branch',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: '',
                        name: 'dev2',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.from = this.temp['branch_dev'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 5911,
                    Id: '5',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 5912,
                    Id: '6',
                    TestName: 'Get all branches',
                    Url: '/sites/git/$admin_path/get-git-branch-list',
                    Body: {
                        takeFresh: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === 'dev2')).value).eql('dev2');`,
                    // @formatter:on
                },
                {
                    No: 5913,
                    Id: '7',
                    TestName: 'Delete above added branch',
                    Url: '/sites/git/$admin_path/delete-branch',
                    Body: {
                        name: 'dev2',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5914,
                    Id: '8',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 5915,
                    Id: '9',
                    TestName: 'Get all branches',
                    Url: '/sites/git/$admin_path/get-git-branch-list',
                    Body: {
                        takeFresh: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).to.not.include({ name: 'dev2', value: 'dev2' });`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['user_data'];`,
                    // @formatter:on
                },
                {
                    TestName: 'JOHN create branch \'br_john_1\' Commit that branch',
                },
                {
                    No: 5916,
                    Id: '10',
                    TestName: 'Create new branch \'br_john_1\' using \'John\' user from \'dev\'',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: 'master',
                        name: 'br_john_1',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5917,
                    Id: '11',
                    TestName: 'Select \'br_john_1\' branch in \'John\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_john_1',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_john_1');`,
                    // @formatter:on
                },
                {
                    No: 5918,
                    Id: '12',
                    TestName: 'Commit in \'br_john_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny - Pull \'br_john_1\' branch in \'Danny\' user - create branch \'br_danny_1\' from \'br_john_1\' - Commit that \'br_danny_1\' branch',
                },
                {
                    No: 5919,
                    Id: '13',
                    TestName: 'Select \'br_john_1\' branch in \'Danny\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_john_1',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_john_1');`,
                    // @formatter:on
                },
                {
                    TestName: '13A, 14A, 14B is for, After pull secret and notes should not be delete from the database',
                },
                {
                    No: 5920,
                    Id: '14',
                    TestName: 'Pull \'br_john_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5921,
                    Id: '14B',
                    TestName: 'Get all sceret of Danny user',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let obj = _.find(resp.data, o=>o.name==='S3 Service');
                        expect(obj.keysCode.length).gte(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 5922,
                    Id: '15',
                    TestName: 'Create new branch \'br_danny_1\' using \'Danny\' user from user JOHN branch \'br_john_1\'',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: 'br_john_1',
                        name: 'br_danny_1',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5923,
                    Id: '16',
                    TestName: 'Select \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_danny_1',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_danny_1');`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Pull branch \'br_danny_1\' Commit that branch',
                },
                {
                    No: 5924,
                    Id: '17',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5925,
                    Id: '18',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Custom API operations',
                },
                {
                    No: 5926,
                    Id: '19',
                    TestName: '\'Danny\', add new custom API With pre/post hooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5023']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('dannyAddThisSampleCustomApi');`,
                    // @formatter:on
                },
                {
                    No: 5927,
                    Id: '20',
                    TestName: 'Get git status of Danny and check we got above added custom API or not',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/dannyAddThisSampleCustomApi.config.ts',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/dannyAddThisSampleCustomApi.docs.json',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/dannyAddThisSampleCustomApi.ts',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/dannyAddThisSampleCustomApi.yaml',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/post-hooks/post_1.ts',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/post-hooks/post_2.ts',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/pre-hooks/pre_1.ts',
                            'added, staged : src/custom_apis/dannyAddThisSampleCustomApi/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5928,
                    Id: '21',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5929,
                    Id: '22',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5930,
                    Id: '23',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5931,
                    Id: '24',
                    TestName: 'Get all custom APIs and check above API is there or not',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "dannyAddThisSampleCustomApi")).path).contains("/dannyAddThisSampleCustomApi");`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Instances related operations',
                },
                {
                    No: 5932,
                    Id: '25',
                    TestName: '\'Danny\' user add new instance \'mongo_ins_new\'',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongo_ins_new");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_new'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 5933,
                    Id: '26',
                    TestName: '\'Danny\' user add new database \'new_db_car\'',
                    Url: '/sites/instances/$admin_path/$instanceName/databases',
                    Body: {
                        name: 'new_db_car',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_new'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5934,
                    Id: '27',
                    TestName: '\'Danny\' user add database settings for \'new_db_car\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5038']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.instanceName = this.temp['mongo_ins_new'].name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.databaseName).eql("new_db_car");`,
                    // @formatter:on
                },
                {
                    No: 5935,
                    Id: '28',
                    TestName: '\'Danny\' user add new Collection \'new_col_engine\'',
                    Url: '/sites/instances/$admin_path/$instanceName/new_db_car/collections',
                    Body: {
                        name: 'new_col_engine',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_new'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5936,
                    Id: '29',
                    TestName: '\'Danny\' user add instance-api-settings for \'new_col_engine\' collection',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5028']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.instanceName = this.temp['mongo_ins_new'].name;
                    `,
                    // @formatter:on
                },
                {
                    No: 5937,
                    Id: '30',
                    TestName: '\'Danny\' user add Schema for \'new_col_engine\' collection',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.instanceName = this.temp['mongo_ins_new'].name;
                    `,
                    // @formatter:on
                },
                {
                    No: 5938,
                    Id: '31',
                    TestName: '\'Danny\' user add API setting for \'new_col_engine\' collection, \'get_all\' API',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5030']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.instanceName = this.temp['mongo_ins_new'].name;
                    `,
                    // @formatter:on
                },
                {
                    No: 5939,
                    Id: '32',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/new_col_engine/SCHEMA_GET_ALL.config.ts',
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/new_col_engine/SCHEMA_GET_ALL.yaml',
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/new_col_engine/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongo_ins_new/new_db_car/new_col_engine/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongo_ins_new/mongo_ins_new.yaml',
                            'added, staged : src/schemas/mongo_ins_new/new_db_car/new_col_engine.config.ts',
                            'added, staged : src/schemas/mongo_ins_new/new_db_car/new_col_engine.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5940,
                    Id: '33',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5941,
                    Id: '34',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5942,
                    Id: '35',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5943,
                    Id: '36',
                    TestName: 'Get all instances for Danny user',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "mongo_ins_new")).type).eql("MONGO_DB");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_new'] = _.find(resp.data, o=>o.name === "mongo_ins_new");`,
                    // @formatter:on
                },
                {
                    No: 5944,
                    Id: '37',
                    TestName: 'Get all databases for above added instances',
                    Url: '/sites/instances/$admin_path/get-databases',
                    Body: { instanceIds: [] },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceIds.push(this.temp['mongo_ins_new']._id);
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data[0], o=>o.db === "new_db_car")).db).contains("new_db_car");`,
                    // @formatter:on
                },
                {
                    No: 5945,
                    Id: '38',
                    TestName: 'Get all collection for above database',
                    Url: '/sites/instances/$admin_path/get-collections',
                    Body: [
                        {
                            instance: '',
                            database: 'new_db_car',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0].instanceName = this.temp['mongo_ins_new'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data[0], o=>o.name === "new_col_engine")).name).contains("new_col_engine");`,
                    // @formatter:on
                },
                {
                    No: 5946,
                    Id: '39',
                    TestName: 'Get database settings for "new_db_car"',
                    Url: '/sites/instance-api-settings/$admin_path/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5037']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.temp['mongo_ins_new'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.databaseName).eql("new_db_car");`,
                    // @formatter:on
                },
                {
                    No: 5947,
                    Id: '40',
                    TestName: 'Get Collection settings for "new_db_car"',
                    Url: '/sites/instance-api-settings/$admin_path/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.temp['mongo_ins_new'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.collectionName).eql("new_col_engine");`,
                    // @formatter:on
                },
                {
                    No: 5948,
                    Id: '41',
                    TestName: 'Get SCHEMA_GET_ALL API settings for "new_col_engine"',
                    Url: '/sites/instance-api-settings/$admin_path/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5040']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = this.temp['mongo_ins_new'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.collectionName).eql("new_col_engine");
                        expect(resp.data.apiId).eql("SCHEMA_GET_ALL");
                    `,
                    // @formatter:on
                },
                {
                    No: 5949,
                    Id: '42',
                    TestName: 'Delete above added database',
                    Url: '/sites/instances/$admin_path/remove-database',
                    Body: {
                        instanceName: '',
                        databaseName: 'new_db_car',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName= this.temp['mongo_ins_new'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Schedulers operations',
                },
                {
                    No: 5950,
                    Id: '43',
                    TestName: '\'Danny\' user add new Scheduler \'sc_1\'',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('sc_1');`,
                    // @formatter:on
                },
                {
                    No: 5951,
                    Id: '44',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/schedulers/sc_1/sc_1.ts',
                            'added, staged : src/schedulers/sc_1/sc_1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5952,
                    Id: '45',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5953,
                    Id: '46',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5954,
                    Id: '47',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5955,
                    Id: '48',
                    TestName: 'Get all scheduler and check above \'sc_1\'',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "sc_1")).isActive).eql(true);`,
                    // @formatter:on
                },
                {
                    TestName: '43A to 43D For Ticket 431 Danny Update secret and it should not go in to the commit',
                },
                {
                    No: 5956,
                    Id: '43A',
                    TestName: 'Danny user get all secret',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sec-danny'] = _.find(resp.data, o=>o.isDefault===true);`,
                    // @formatter:on
                },
                {
                    No: 5957,
                    Id: '43B',
                    TestName: 'Update Danny\'s default secret',
                    Url: '/sites/secrets/',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl+this.temp['sec-danny']._id;
                        body = this.temp['sec-danny'];
                        body.name = 'Bhavesh';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('Bhavesh');`,
                    // @formatter:on
                },
                {
                    No: 5958,
                    Id: '43C',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5959,
                    Id: '43D',
                    TestName: 'Update Danny\'s default secret to original form',
                    Url: '/sites/secrets/',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl+this.temp['sec-danny']._id;
                        body = this.temp['sec-danny'];
                        body.name = 'S3 Service';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('S3 Service');`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny System APIs operations',
                },
                {
                    No: 5960,
                    Id: '49',
                    TestName: '\'Danny\' user add new system api pre/post hooks',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5033']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.apiId).eql("ENCRYPT_DATA");
                        expect(resp.data.postHooks.length).eql(2);
                        expect(resp.data.preHooks.length).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 5961,
                    Id: '50',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/system_api_hooks/post_1/post_1.ts',
                            'added, staged : src/system_api_hooks/post_1/post_1.yaml',
                            'added, staged : src/system_api_hooks/post_2/post_2.ts',
                            'added, staged : src/system_api_hooks/post_2/post_2.yaml',
                            'added, staged : src/system_api_hooks/pre_1/pre_1.ts',
                            'added, staged : src/system_api_hooks/pre_1/pre_1.yaml',
                            'added, staged : src/system_api_hooks/pre_2/pre_2.ts',
                            'added, staged : src/system_api_hooks/pre_2/pre_2.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5962,
                    Id: '51',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5963,
                    Id: '52',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5964,
                    Id: '53',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5965,
                    Id: '54',
                    TestName: 'Get System APIs list',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let systemApi = _.find(resp.data, o=>o.id === "ENCRYPT_DATA");
                        expect((_.find(systemApi.codeVersions[0].postHooks, o=>o.name === "post_1")).name).eql("post_1");
                        expect((_.find(systemApi.codeVersions[0].postHooks, o=>o.name === "post_2")).name).eql("post_2");
                        expect((_.find(systemApi.codeVersions[0].preHooks, o=>o.name === "pre_1")).name).eql("pre_1");
                        expect((_.find(systemApi.codeVersions[0].preHooks, o=>o.name === "pre_2")).name).eql("pre_2");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-hoo-setting']= (_.find(resp.data, o=>o._id === "ENCRYPT_DATA")).systemApiHooks;`,
                    // @formatter:on
                },
                {
                    No: 5966,
                    Id: '54A',
                    TestName: 'Delete system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-hoo-setting'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-hoo-setting']);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Instance APIs pre/post hooks operations',
                },
                {
                    No: 5967,
                    Id: '55',
                    TestName: 'Get all instances for Danny user',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "mongo_ins_new")).type).eql("MONGO_DB");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_new'] = _.find(resp.data, o=>o.name === "mongo_ins_new");`,
                    // @formatter:on
                },
                {
                    No: 5968,
                    Id: '56',
                    TestName: '\'Danny\' user add pre/post hooks in Instance API Get_All',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5034']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.instanceName = this.temp['mongo_ins_new'].name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.apiId).eql("GEN_GET_ALL");
                        expect(resp.data.postHooks.length).eql(2);
                        expect(resp.data.preHooks.length).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 5969,
                    Id: '57',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_hooks/post_1/post_1.ts',
                            'added, staged : src/instance_api_hooks/post_1/post_1.yaml',
                            'added, staged : src/instance_api_hooks/post_2/post_2.ts',
                            'added, staged : src/instance_api_hooks/post_2/post_2.yaml',
                            'added, staged : src/instance_api_hooks/pre_1/pre_1.ts',
                            'added, staged : src/instance_api_hooks/pre_1/pre_1.yaml',
                            'added, staged : src/instance_api_hooks/pre_2/pre_2.ts',
                            'added, staged : src/instance_api_hooks/pre_2/pre_2.yaml',
                            'deleted, staged : src/system_api_hooks/post_1/post_1.ts',
                            'deleted, staged : src/system_api_hooks/post_1/post_1.yaml',
                            'deleted, staged : src/system_api_hooks/post_2/post_2.ts',
                            'deleted, staged : src/system_api_hooks/post_2/post_2.yaml',
                            'deleted, staged : src/system_api_hooks/pre_1/pre_1.ts',
                            'deleted, staged : src/system_api_hooks/pre_1/pre_1.yaml',
                            'deleted, staged : src/system_api_hooks/pre_2/pre_2.ts',
                            'deleted, staged : src/system_api_hooks/pre_2/pre_2.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5970,
                    Id: '58',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5971,
                    Id: '59',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5972,
                    Id: '60',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5973,
                    Id: '61',
                    TestName: 'Get all instances for Danny user',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "mongo_ins_new")).type).eql("MONGO_DB");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_new'] = _.find(resp.data, o=>o.name === "mongo_ins_new");`,
                    // @formatter:on
                },
                {
                    No: 5974,
                    Id: '62',
                    TestName: 'Get all instance api list and check pre/post hook in Get_All',
                    Url: '/sites/instances/danny/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5041']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let ev1 = _.find(resp.data, o=>o.id === "GEN_GET_ALL");
                        for (let item of ev1.codeVersions) {
                            expect(item.postHooks.length).eql(2);
                            expect(item.preHooks.length).eql(2);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 5975,
                    Id: '74',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Event and WS_event related operations In event added Third party API, custom, system and instance APIs',
                },
                {
                    No: 5976,
                    Id: '76',
                    TestName: 'Get all instances for Danny user',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "mongo_ins_new")).type).eql("MONGO_DB");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_new'] = _.find(resp.data, o=>o.name === "mongo_ins_new");`,
                    // @formatter:on
                },
                {
                    No: 5977,
                    Id: '78',
                    TestName: 'Get all custom APIs and check above API is there or not',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['danny_added_custom_api'] = _.find(resp.data, o=>o.name === "dannyAddThisSampleCustomApi")`,
                    // @formatter:on
                },
                {
                    No: 5978,
                    Id: '79',
                    TestName: '\'Danny\' user add new event \'ev_1\' with listener \'ls1_ev1\'',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5031']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.triggerOnApis[0].instanceName = this.temp['mongo_ins_new'].name;
                        body.triggerOnApis[1].instanceName = this.temp['mongo_ins_new'].name;
                        body.triggerOnApis[2].instanceName = this.temp['mongo_ins_new'].name;
                        body.triggerOnApis[5].customApiName = this.temp['danny_added_custom_api'].name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ev_1");`,
                    // @formatter:on
                },
                {
                    No: 5979,
                    Id: '80',
                    TestName: '\'Danny\' user add new WS event \'ws_ev_1\'',
                    Url: '/sites/web-socket-events',
                    Body: {
                        name: 'ws_ev_1',
                        user: '',
                        apiCategory: 'WEB_SOCKET_EVENT',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ws_ev_1");`,
                    // @formatter:on
                },
                {
                    No: 5980,
                    Id: '81',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/events/ev_1/ev_1.yaml',
                            'added, staged : src/events/ev_1/listeners/ls1_ev1/ls1_ev1.ts',
                            'added, staged : src/web_socket_events/ws_ev_1/ws_ev_1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5981,
                    Id: '82',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5982,
                    Id: '83',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5983,
                    Id: '84',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5984,
                    Id: '85',
                    TestName: 'Get All events',
                    Url: '/sites/am-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ev_1'] = _.find(resp.data, o=>o.name === "ev_1");`,
                    // @formatter:on
                },
                {
                    No: 5985,
                    Id: '86',
                    TestName: 'Get \'ev_1\' event',
                    Url: '/sites/am-events/$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['ev_1']._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.name).eql("ev_1");
                        expect((_.find(resp.data.triggerOnApis, o=>o.instanceApiName === "SCHEMA_GET_ALL")).collectionName).contains("customers");
                        expect((_.find(resp.data.triggerOnApis, o=>o.instanceApiName === "SCHEMA_POST_COUNT")).collectionName).contains("customers_strs");
                        expect((_.find(resp.data.triggerOnApis, o=>o.instanceApiName === "SCHEMA_UPDATE_MANY")).collectionName).contains("customers_strs");
                        expect((_.find(resp.data.triggerOnApis, o=>o.systemApiName === "HASH_DATA")).apiCategory).contains("SYSTEM_APIS");
                        expect((_.find(resp.data.triggerOnApis, o=>o.systemApiName === "CALL_EXTERNAL_API")).apiCategory).contains("SYSTEM_APIS");
                        expect((_.find(resp.data.triggerOnApis, o=>o.apiCategory === "CUSTOM_APIS")).customApiName).eql("dannyAddThisSampleCustomApi");
                        expect((_.find(resp.data.eventListeners, o=>o.name === "ls1_ev1")).name).contains("ls1_ev1");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Utilities class',
                },
                {
                    No: 5986,
                    Id: '87',
                    TestName: 'Add new Utility class to \'Danny\' user',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5043']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Utility_1");`,
                    // @formatter:on
                },
                {
                    No: 5987,
                    Id: '87A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 5988,
                    Id: '88',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/utility_classes/utils---Utility_1/Utility_1.yaml',
                            'added, staged : src/utility_classes/utils---Utility_1/versions/-1/Utility_1.ts',
                            'added, staged : src/utility_classes/utils---Utility_1/versions/1.0.0/1.0.0.ts',
                            'modified, staged : tsconfig.json',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5989,
                    Id: '89',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5990,
                    Id: '90',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5991,
                    Id: '91',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5992,
                    Id: '92',
                    TestName: 'Get all Utilities and check above added',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "Utility_1")).name).contains("Utility_1");`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Log profiles',
                },
                {
                    No: 5993,
                    Id: '93',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("All_select_log_profile");`,
                    // @formatter:on
                },
                {
                    No: 5994,
                    Id: '94',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/log_profiles/All_select_log_profile/All_select_log_profile.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 5995,
                    Id: '95',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 5996,
                    Id: '96',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 5997,
                    Id: '97',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5998,
                    Id: '98',
                    TestName: 'Get all log profiles',
                    Url: '/sites/log-profile/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "All_select_log_profile")).isDefault).eql(false);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Add Database migration',
                },
                {
                    No: 5999,
                    Id: '99',
                    TestName: 'Add Databases mingration',
                    Url: '/sites/databases-migration',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("db_migration");`,
                    // @formatter:on
                },
                {
                    No: 6000,
                    Id: '99A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6001,
                    Id: '100',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/database_migrations/db_migration/db_migration.ts',
                            'added, staged : src/database_migrations/db_migration/db_migration.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6002,
                    Id: '101',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6003,
                    Id: '102',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6004,
                    Id: '103',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6005,
                    Id: '104',
                    TestName: 'Get all database migration',
                    Url: '/sites/databases-migration/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "db_migration")).order).eql(1232);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['data-mig']= (_.find(resp.data, o=>o.name === "db_migration"))._id;`,
                    // @formatter:on
                },
                {
                    TestName: '104A, 104B for ticket 576',
                },
                {
                    No: 6006,
                    Id: '104A',
                    TestName: 'Execute above data migration script',
                    Url: '/sites/instances/execute-data-migration-script',
                    Body: [
                        '',
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body[0] = this.temp['data-mig'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0]).eql(this.temp['data-mig']);`,
                    // @formatter:on
                },
                {
                    No: 6007,
                    Id: '104B',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6009,
                    Id: '105A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6011,
                    Id: '107',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6012,
                    Id: '108',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6013,
                    Id: '109',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Update sandbox settings',
                },
                {
                    No: 6015,
                    Id: '111',
                    TestName: 'Update sandbox settings',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5047']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                },
                {
                    No: 6016,
                    Id: '111A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6017,
                    Id: '112',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : package.json',
                            'modified, staged : src/admin_user/data.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6018,
                    Id: '113',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6019,
                    Id: '114',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6020,
                    Id: '115',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6021,
                    Id: '116',
                    TestName: 'Get sanbox settings',
                    Url: '/sites/users/settings/get-settings?adminId=$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data.sandbox.environments.javascript.packages, o=>o.name === "date-fns")).version).eql('2.29.2');`,
                    // @formatter:on
                },
                {
                    TestName: 'Danny Add group',
                },
                {
                    No: 6022,
                    Id: '117',
                    TestName: 'Add new group',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 6023,
                    Id: '117A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6024,
                    Id: '118',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/groups/group_1/group_1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6025,
                    Id: '119',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6026,
                    Id: '120',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6027,
                    Id: '121',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6028,
                    Id: '122',
                    TestName: 'Get all groups',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=>o.name === "group_1")).name).eql("group_1");

                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Danny user permission',
                },
                {
                    No: 6029,
                    Id: '123',
                    TestName: 'Add user permission',
                    Url: '/sites/api-users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("user_11");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-user-123'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6030,
                    Id: '123A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6031,
                    Id: '124',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/user_11/user_11.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6032,
                    Id: '125',
                    TestName: 'Commit in \'br_danny_1\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6033,
                    Id: '126',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6034,
                    Id: '127',
                    TestName: 'Pull \'br_danny_1\' branch in \'Danny\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6035,
                    Id: '128',
                    TestName: 'Get all api user permission',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name === "user_11")).username).eql("user_11");`,
                    // @formatter:on
                },
                {
                    TestName: 'Kevin Check above Changes are there in Kevin',
                },
                {
                    No: 6036,
                    Id: '501',
                    TestName: 'Get All events',
                    Url: '/sites/am-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.name)).not.to.include.members(['ev_1']);`,
                    // @formatter:on
                },
                {
                    No: 6037,
                    Id: '502',
                    TestName: 'Get All WS events',
                    Url: '/sites/web-socket-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.apiName)).not.to.include('ws_ev_1');`,
                    // @formatter:on
                },
                {
                    No: 6038,
                    Id: '503',
                    TestName: 'Get All Instances',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.name)).not.to.include.members(['mongo_ins_new']);`,
                    // @formatter:on
                },
                {
                    No: 6039,
                    Id: '505',
                    TestName: 'Get All Custom APIs',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.name)).not.to.include.members(['dannyAddThisSampleCustomApi']);`,
                    // @formatter:on
                },
                {
                    No: 6040,
                    Id: '506',
                    TestName: 'Get All Schedulers',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6041,
                    Id: '507',
                    TestName: 'Get System APIs list',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountKevin.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let systemApi = _.find(resp.data, o=>o.id === "ENCRYPT_DATA");
                        expect(systemApi.codeVersions[0].postHooks.length).eql(0);
                        expect(systemApi.codeVersions[0].preHooks.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 6042,
                    Id: '508',
                    TestName: 'Get all utilities',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.name)).not.to.include.members(['Utility_1']);`,
                    // @formatter:on
                },
                {
                    No: 6043,
                    Id: '509',
                    TestName: 'Get all log profiles',
                    Url: '/sites/log-profile/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6044,
                    Id: '510',
                    TestName: 'Get all database migration',
                    Url: '/sites/databases-migration/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.map(o => o.name)).not.to.include.members(['db_migration']);`,
                    // @formatter:on
                },
                {
                    No: 6046,
                    Id: '512',
                    TestName: 'Get sanbox settings',
                    Url: '/sites/users/settings/get-settings?adminId=$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountKevin._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data.sandbox.environments.javascript.packages, o=>o.name === "date-fns")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6047,
                    Id: '513',
                    TestName: 'Get all groups',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "group_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6048,
                    Id: '514',
                    TestName: 'Get all api user permission',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "user_11")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    TestName: 'John (Admin) Check above Changes are there in John',
                },
                {
                    No: 6049,
                    Id: '601',
                    TestName: 'Get All events',
                    Url: '/sites/am-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6050,
                    Id: '602',
                    TestName: 'Get All WS events',
                    Url: '/sites/web-socket-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6051,
                    Id: '603',
                    TestName: 'Get All Instances',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6052,
                    Id: '605',
                    TestName: 'Get All Custom APIs',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6053,
                    Id: '606',
                    TestName: 'Get All Schedulers',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6054,
                    Id: '607',
                    TestName: 'Get System APIs list',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let systemApi = _.find(resp.data, o=>o.id === "ENCRYPT_DATA");
                        expect(systemApi.codeVersions[0].postHooks.length).eql(0);
                        expect(systemApi.codeVersions[0].preHooks.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 6055,
                    Id: '608',
                    TestName: 'Get all utilities',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6056,
                    Id: '609',
                    TestName: 'Get all log profiles',
                    Url: '/sites/log-profile/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6057,
                    Id: '610',
                    TestName: 'Get all database migration',
                    Url: '/sites/databases-migration/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6059,
                    Id: '612',
                    TestName: 'Get sanbox settings',
                    Url: '/sites/users/settings/get-settings?adminId=$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data.sandbox.environments.javascript.packages, o=>o.name === "date-fns")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6060,
                    Id: '613',
                    TestName: 'Get all groups',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "group_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6061,
                    Id: '614',
                    TestName: 'Get all api user permission',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "user_11")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    TestName: 'Test user (Admin) Check above Changes are there in Test user',
                },
                {
                    No: 6062,
                    Id: '701',
                    TestName: 'Get All events',
                    Url: '/sites/am-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "ev_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6063,
                    Id: '702',
                    TestName: 'Get All WS events',
                    Url: '/sites/web-socket-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "ws_ev_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6064,
                    Id: '703',
                    TestName: 'Get All Instances',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "mongo_ins_new")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6065,
                    Id: '705',
                    TestName: 'Get All Custom APIs',
                    Url: '/sites/functions/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "dannyAddThisSampleCustomApi")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6066,
                    Id: '706',
                    TestName: 'Get All Schedulers',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "sc_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6067,
                    Id: '707',
                    TestName: 'Get System APIs list',
                    Url: '/sites/instances/$admin_path/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6068,
                    Id: '708',
                    TestName: 'Get all utilities',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "Utility_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6069,
                    Id: '709',
                    TestName: 'Get all log profiles',
                    Url: '/sites/log-profile/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "All_select_log_profile")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6070,
                    Id: '710',
                    TestName: 'Get all database migration',
                    Url: '/sites/databases-migration/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "db_migration")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6072,
                    Id: '712',
                    TestName: 'Get sanbox settings',
                    Url: '/sites/users/settings/get-settings?adminId=$admin_path',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data.sandbox.environments.javascript.packages, o=>o.name === "date-fns")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6073,
                    Id: '713',
                    TestName: 'Get all groups',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "group_1")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 6074,
                    Id: '714',
                    TestName: 'Get all api user permission',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.name === "user_11")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    TestName: '129 to 131 for ticket 582',
                },
                {
                    No: 6075,
                    Id: '129',
                    TestName: 'Get all developer users of JOHN admin',
                    Url: '/sites/users/query',
                    Body: {
                        find: {
                            active: true,
                            userType: 'DEVELOPER',
                            user: '',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=>o.apiPath === 'danny')).name).eql("Danny");
                        expect((_.find(resp.data, o=>o.apiPath === 'kevin')).name).eql("Kevin");
                    `,
                    // @formatter:on
                },
                {
                    No: 6076,
                    Id: '130',
                    TestName: 'Pull \'br_danny_1\' branch in \'John\' user',
                    Url: '/sites/git/$admin_path/sync-branch',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6077,
                    Id: '131',
                    TestName: 'Get all developer users of JOHN admin',
                    Url: '/sites/users/query',
                    Body: {
                        find: {
                            active: true,
                            userType: 'DEVELOPER',
                            user: '',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=>o.apiPath === 'danny')).name).eql("Danny");
                        expect((_.find(resp.data, o=>o.apiPath === 'kevin')).name).eql("Kevin");
                    `,
                    // @formatter:on
                },
                {
                    TestName: '132,133,134 for ticket 541',
                },
                {
                    No: 6078,
                    Id: '132',
                    TestName: 'Get git status of Danny and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6079,
                    Id: '133',
                    TestName: 'Update Danny user info',
                    Url: '/sites/users/',
                    Method: 'put',
                    Body: {
                        gitCommitUserEmail: 'danny@dasnny.com',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + ST.g.devAccountDanny._id;`,
                    // @formatter:on
                },
                {
                    No: 6080,
                    Id: '134',
                    TestName: 'Get git status of Danny and check above changes should not come in the Git status',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: '135 to 156 for ticket 602',
                },
                {
                    No: 6081,
                    Id: '135',
                    TestName: 'Get all branches for Admin Test user',
                    Url: '/sites/git/$admin_path/get-git-branch-list',
                    Body: {
                        takeFresh: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        for (let item of resp.data) {
                            if (item.name === "master") this.temp['branch_dev'] = item;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6082,
                    Id: '136',
                    TestName: 'Create new branch br_test',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: '',
                        name: 'br_test',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.from = this.temp['branch_dev'].name;
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 6083,
                    Id: '137',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6084,
                    Id: '138',
                    TestName: 'Select \'br_test\' branch in \'Test\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_test',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_test');`,
                    // @formatter:on
                },
                {
                    No: 6085,
                    Id: '139',
                    TestName: 'Commit in \'br_test\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6086,
                    Id: '140',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6094,
                    Id: '148',
                    TestName: 'Get all inventory > customers in Test user',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('mongodb', 'mysql_8');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 6100,
                    Id: '154',
                    TestName: 'Get one customer to get phone number',
                    Method: 'get',
                    QueryParams: {
                        limit: 1,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['phone'] = resp.data[0].phone;`,
                    // @formatter:on
                },
                {
                    No: 6101,
                    Id: '155',
                    TestName: 'isValidDataForTable\' Method using for \'unique\' error_type',
                    Url: '/system-api/$admin_path/is-valid-data-for-table',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5004']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instance = tab.tabSettings.ins;finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.data.phone = this.temp['phone'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].type).eql('unique');
                        expect(resp.data[0].field).eql('phone');
                        expect(resp.data[0].message).contains("Please provide unique value");
                        expect(resp.data[0].code).eql(400);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['phone'];`,
                    // @formatter:on
                },
                {
                    No: 6103,
                    Id: '157',
                    TestName: 'Get above 123 test case API user',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'user_11',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-user'] = (_.find(resp.data, o=>o.name==='user_11'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6104,
                    Id: '158',
                    TestName: 'Delete above Api user permission',
                    Url: '/sites/api-users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['api-user'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['api-user']);`,
                    // @formatter:on
                },
                {
                    TestName: '159 to 183 for ticket 669',
                },
                {
                    No: 6105,
                    Id: '159',
                    TestName: 'Create new branch',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: 'master',
                        name: 'john_auto_increment',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6106,
                    Id: '160',
                    TestName: 'Select \'john_auto_increment\' branch in \'John\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'john_auto_increment',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('john_auto_increment');`,
                    // @formatter:on
                },
                {
                    No: 6107,
                    Id: '161',
                    TestName: 'Commit in \'john_auto_increment\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6108,
                    Id: '162',
                    TestName: '\'John\' user add new instance \'mongo_ins_john\'',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUserJohn._id.toString();
                        body.name = 'mongo_ins_john';
                        body.label= 'mongo_ins_john';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongo_ins_john");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_john'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6109,
                    Id: '163',
                    TestName: 'Add new database in John admin user mongodb >> newJohnDb >> newCol',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'newJohnDb',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUserJohn.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_john'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6110,
                    Id: '164',
                    TestName: 'Add new Collection in above added DB',
                    Url: '/sites/instances/$apiPath/$instanceName/newJohnDb/collections',
                    Body: {
                        name: 'newJohnCol',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$apiPath', ST.g.adminUserJohn.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_john'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6111,
                    Id: '165',
                    TestName: 'Save schema for above collection',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.collectionName = 'newJohnCol';
                        body.databaseName = 'newJohnDb';
                        body.instanceName = this.temp['mongo_ins_john'].name;
                        body.user = ST.g.adminUserJohn._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 6112,
                    Id: '166',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6113,
                    Id: '167',
                    TestName: 'Get token of the API user of JOHN admin user',
                    Url: '/system-api/john/token',
                    Body: {
                        u: 'git_tests',
                        p: '12345',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `await ST.ML.m.GitServerTestUtils.ensureApiUser(ST.g.adminUserJohn);`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['JohnAPIUserToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 6114,
                    Id: '168',
                    TestName: 'Remove ST.accessToken so it will not set default authorization',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['token'] = ST.g.token;
                        ST.g.token = this.temp['JohnAPIUserToken'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6115,
                    Id: '169',
                    TestName: 'Here, we are save some data in added collection and it will create auto-increment',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('mongodb', this.temp['mongo_ins_john'].name);
                        finalUrl = finalUrl.replace('test', 'john');
                        finalUrl = finalUrl.replace('inventory', 'newJohnDb');
                        finalUrl = finalUrl.replace('customers', 'newJohnCol');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).eql(100);
                        expect(resp.data[1].customer_id).eql(101);
                    `,
                    // @formatter:on
                },
                {
                    No: 6116,
                    Id: '170',
                    TestName: 'Get git status of Admin John user',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/git_tests/git_tests.yaml',
                            'added, staged : src/auto_increments/auto_increments_john_auto_increment.yml',
                            'added, staged : src/groups/git_tests/git_tests.yaml',
                            'added, staged : src/instances/mongo_ins_john/mongo_ins_john.yaml',
                            'added, staged : src/schemas/mongo_ins_john/newJohnDb/newJohnCol.config.ts',
                            'added, staged : src/schemas/mongo_ins_john/newJohnDb/newJohnCol.yaml',
                            'modified, staged : src/types/db-interfaces.d.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6117,
                    Id: '171',
                    TestName: 'Commit in \'john_auto_increment\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6118,
                    Id: '172',
                    TestName: 'Get git status of Admin John user and check if there any file remaining',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'For Danny user',
                },
                {
                    No: 6119,
                    Id: '173',
                    TestName: 'Get git status of Danny',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/api_users/user_11/user_11.yaml',
                            'modified, staged : src/types/db-interfaces.d.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6120,
                    Id: '174',
                    TestName: 'Commit danny',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6121,
                    Id: '175',
                    TestName: '\'Danny\' user add new instance \'mongo_ins_danny\'',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'mongo_ins_danny';
                        body.label= 'mongo_ins_danny';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongo_ins_danny");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongo_ins_danny'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6122,
                    Id: '176',
                    TestName: 'Add new database in John admin user mongodb >> newDannyDb >> newDannyCol',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'newDannyDb',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_danny'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6123,
                    Id: '177',
                    TestName: 'Add new Collection in above added DB',
                    Url: '/sites/instances/$apiPath/$instanceName/newDannyDb/collections',
                    Body: {
                        name: 'newDannyCol',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                        finalUrl = finalUrl.replace('$instanceName', this.temp['mongo_ins_danny'].name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6124,
                    Id: '178',
                    TestName: 'Save schema for above collection',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7011']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.collectionName = 'newDannyCol';
                        body.databaseName = 'newDannyDb';
                        body.instanceName = this.temp['mongo_ins_danny'].name;
                        body.user = ST.g.devAccountDanny._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 6125,
                    Id: '179',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6126,
                    Id: '180',
                    TestName: 'Get token of the API user of Danny admin user',
                    Url: '/system-api/danny/token',
                    Body: {
                        u: 'git_tests',
                        p: '12345',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `await ST.ML.m.GitServerTestUtils.ensureApiUser(ST.g.devAccountDanny);`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['DannyAPIUserToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 6127,
                    Id: '181',
                    TestName: 'Remove ST.accessToken so it will not set default authorization',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `ST.g.token = this.temp['DannyAPIUserToken'];`,
                    // @formatter:on
                },
                {
                    No: 6128,
                    Id: '182',
                    TestName: 'Here, we are save some data in added collection and it will create auto-increment',
                    Params: '/save-single-or-multiple',
                    Body: [
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                        {
                            last_login: '2023-05-05T04:22:37.257Z',
                        },
                    ],
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('mongodb', this.temp['mongo_ins_danny'].name);
                        finalUrl = finalUrl.replace('test', 'danny');
                        finalUrl = finalUrl.replace('inventory', 'newDannyDb');
                        finalUrl = finalUrl.replace('customers', 'newDannyCol');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0].customer_id).gte(100);
                        expect(resp.data[1].customer_id).gte(101);
                    `,
                    // @formatter:on
                },
                {
                    No: 6129,
                    Id: '183',
                    TestName: 'Get git status of Admin Danny user',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/git_tests/git_tests.yaml',
                            'added, staged : src/groups/git_tests/git_tests.yaml',
                            'added, staged : src/instances/mongo_ins_danny/mongo_ins_danny.yaml',
                            'added, staged : src/schemas/mongo_ins_danny/newDannyDb/newDannyCol.config.ts',
                            'added, staged : src/schemas/mongo_ins_danny/newDannyDb/newDannyCol.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `ST.g.token = this.temp['token'];`,
                    // @formatter:on
                },
                {
                    TestName: '184 to 193 For ticket 628 for revert modified AM_Test_cases',
                },
                {
                    No: 6130,
                    Id: '184',
                    TestName: 'Get git status of Danny',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/git_tests/git_tests.yaml',
                            'added, staged : src/groups/git_tests/git_tests.yaml',
                            'added, staged : src/instances/mongo_ins_danny/mongo_ins_danny.yaml',
                            'added, staged : src/schemas/mongo_ins_danny/newDannyDb/newDannyCol.config.ts',
                            'added, staged : src/schemas/mongo_ins_danny/newDannyDb/newDannyCol.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6131,
                    Id: '185',
                    TestName: 'Commit danny',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6132,
                    Id: '186',
                    TestName: '\'Danny\', add new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('customAPISampleForDannyUser');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customAPISampleForDannyUser'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6133,
                    Id: '187',
                    TestName: 'Add new AM test case',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.testItemId = this.temp['customAPISampleForDannyUser']._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['GitTest1'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6134,
                    Id: '188',
                    TestName: 'Get git status of Danny',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/custom_apis/customAPISampleForDannyUser/customAPISampleForDannyUser.config.ts',
                            'added, staged : src/custom_apis/customAPISampleForDannyUser/customAPISampleForDannyUser.docs.json',
                            'added, staged : src/custom_apis/customAPISampleForDannyUser/customAPISampleForDannyUser.ts',
                            'added, staged : src/custom_apis/customAPISampleForDannyUser/customAPISampleForDannyUser.yaml',
                            'added, staged : src/test_cases/GitTest1/GitTest1.ts',
                            'added, staged : src/test_cases/GitTest1/GitTest1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6135,
                    Id: '189',
                    TestName: 'Commit danny',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6136,
                    Id: '190',
                    TestName: 'Update above AM test case',
                    Url: '/sites/am-test-cases/$id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.testItemId = this.temp['customAPISampleForDannyUser']._id;
                        body.mocks = [];
                        finalUrl = finalUrl.replace('$id', this.temp['GitTest1']._id);
                    `,
                    // @formatter:on
                },
                {
                    No: 6137,
                    Id: '191',
                    TestName: 'Get git status of Danny',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/test_cases/GitTest1/GitTest1.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6138,
                    Id: '192',
                    TestName: 'Revert above modified AM test case',
                    Url: '/sites/git/danny/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/test_cases/GitTest1/GitTest1.yaml"]);`,
                    // @formatter:on
                },
                {
                    No: 6139,
                    Id: '193',
                    TestName: 'Get git status of Danny',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'TICKET_584',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 6140,
                    Id: '1',
                    TestName: 'Create new branch \'br_danny_2\' using \'Danny\' user from \'master\' branch',
                    Url: '/sites/git/$admin_path/create-branch',
                    Body: {
                        from: 'master',
                        name: 'br_danny_2',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 6141,
                    Id: '2',
                    TestName: 'Select \'br_danny_2\' branch in \'Danny\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_danny_2',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_danny_2');`,
                    // @formatter:on
                },
                {
                    No: 6143,
                    Id: '4',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6144,
                    Id: '5',
                    TestName: 'Get git status of Danny and check we should not get anything',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Instance API setup',
                },
                {
                    No: 6145,
                    Id: '6',
                    TestName: 'Save new instance \'mongodb1\'',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongodb1");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['ins-danny'] = resp.data.name;
                        this.temp['ins-danny-id'] = resp.data._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 6146,
                    Id: '7',
                    TestName: 'Save new database in above instance',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'danny_db',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', this.temp['ins-danny']);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 6147,
                    Id: '8',
                    TestName: 'Save new Collection in above Database',
                    Url: '/sites/instances/$apiPath/$instanceName/danny_db/collections',
                    Body: {
                        name: 'danny_col',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', this.temp['ins-danny']);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 6148,
                    Id: '9',
                    TestName: 'Save Schema for above col \'danny_col\'',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                },
                {
                    No: 6149,
                    Id: '10',
                    TestName: 'Add API setting for collection \'danny_col\' and API Get_All',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5030']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                },
                {
                    No: 6150,
                    Id: '11',
                    TestName: 'Add Collection setting for collection \'danny_col\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6151,
                    Id: '12',
                    TestName: 'Add Database setting for Db \'danny_db\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "__DATABASE_SETTINGS__";
                        body.apiId = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                },
                {
                    No: 6152,
                    Id: '13',
                    TestName: 'Add Pre Post hook in the Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Revert Try to revert added above Instance related data',
                },
                {
                    No: 6153,
                    Id: '14',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_hooks/post1/post1.ts',
                            'added, staged : src/instance_api_hooks/post1/post1.yaml',
                            'added, staged : src/instance_api_hooks/pre1/pre1.ts',
                            'added, staged : src/instance_api_hooks/pre1/pre1.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6154,
                    Id: '15',
                    TestName: 'Revert Pre/Post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["HOOKS:instance_api_hooks"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6155,
                    Id: '16',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6156,
                    Id: '17',
                    TestName: 'Revert Database settings changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6157,
                    Id: '18',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6158,
                    Id: '19',
                    TestName: 'Revert API settings changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6159,
                    Id: '20',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6160,
                    Id: '21',
                    TestName: 'Revert Collection settings changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6161,
                    Id: '22',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6162,
                    Id: '23',
                    TestName: 'Revert Schema changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schemas/mongodb1/danny_db/danny_col.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6163,
                    Id: '24',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6164,
                    Id: '25',
                    TestName: 'Revert Instance mongodb1 changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instances/mongodb1/mongodb1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6165,
                    Id: '26',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Instance setup again and commit all added changes',
                },
                {
                    No: 6166,
                    Id: '27',
                    TestName: 'Save new instance \'mongodb1\'',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongodb1");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['ins-danny'] = resp.data.name;
                        this.temp['ins-danny-id'] = resp.data._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 6167,
                    Id: '28',
                    TestName: 'Save new database in above instance',
                    Url: '/sites/instances/$apiPath/$instanceName/databases',
                    Body: {
                        name: 'danny_db',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', this.temp['ins-danny']);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 6168,
                    Id: '29',
                    TestName: 'Save new Collection in above Database',
                    Url: '/sites/instances/$apiPath/$instanceName/danny_db/collections',
                    Body: {
                        name: 'danny_col',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$instanceName', this.temp['ins-danny']);
                        finalUrl = finalUrl.replace('$apiPath', ST.g.devAccountDanny.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 6169,
                    Id: '30',
                    TestName: 'Save Schema for above col \'danny_col\'',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schema-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6170,
                    Id: '31',
                    TestName: 'Add API setting for collection \'danny_col\' and API Get_All',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5030']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-setting-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6171,
                    Id: '32',
                    TestName: 'Add Collection setting for collection \'danny_col\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['col-setting-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6172,
                    Id: '33',
                    TestName: 'Add Database setting for Db \'danny_db\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "__DATABASE_SETTINGS__";
                        body.apiId = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db-setting-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6173,
                    Id: '34',
                    TestName: 'Add Pre Post hook in the Get_all',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['prePost-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6174,
                    Id: '35',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/instance_api_hooks/post1/post1.ts',
                            'added, staged : src/instance_api_hooks/post1/post1.yaml',
                            'added, staged : src/instance_api_hooks/pre1/pre1.ts',
                            'added, staged : src/instance_api_hooks/pre1/pre1.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'added, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'added, staged : src/instances/mongodb1/mongodb1.yaml',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'added, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6175,
                    Id: '36',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6176,
                    Id: '37',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6177,
                    Id: '38',
                    TestName: 'Update new instance \'mongodb1\'',
                    Url: '/sites/instances/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.username = "mongodbs";
                        body._id = this.temp['ins-danny-id'];
                        finalUrl = finalUrl + this.temp['ins-danny-id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.username).eql("mongodbs");
                        console.log(resp.data);
                    `,
                    // @formatter:on
                },
                {
                    No: 6178,
                    Id: '41',
                    TestName: 'Update Schema for above col \'danny_col\'',
                    Url: '/sites/schemas/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6041']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['schema-danny'];
                        body.instanceName = this.temp['ins-danny'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6179,
                    Id: '42',
                    TestName: 'Update API setting for collection \'danny_col\' and API Get_All',
                    Url: '/sites/instance-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6006']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['api-setting-danny'];
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col";
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                },
                {
                    No: 6180,
                    Id: '43',
                    TestName: 'Update Collection setting for collection \'danny_col\'',
                    Url: '/sites/instance-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['col-setting-danny'];
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('false','true');
                    `,
                    // @formatter:on
                },
                {
                    No: 6181,
                    Id: '44',
                    TestName: 'Update Database setting for Db \'danny_db\'',
                    Url: '/sites/instance-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['db-setting-danny'];
                        body.user = ST.g.devAccountDanny._id;
                        body.instance = this.temp['ins-danny'];
                        body.collectionName = "__DATABASE_SETTINGS__";
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.instanceApiSettingCode=body.instanceApiSettingCode.replace('false','true');
                    `,
                    // @formatter:on
                },
                {
                    No: 6182,
                    Id: '45',
                    TestName: 'Update Pre Post hook in the Get_all',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        finalUrl = finalUrl + this.temp['prePost-danny'];
                        body.user = ST.g.devAccountDanny._id;
                        body.instanceName = this.temp['ins-danny'];
                        body.collectionName = "danny_col"; body.databaseName = "danny_db";
                        let pre = body.preHooks[0].hookCode;
                        body.preHooks[0].hookCode = body.postHooks[0].hookCode;
                        body.postHooks[0].hookCode = pre;
                    `,
                    // @formatter:on
                },
                {
                    No: 6183,
                    Id: '46',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instance_api_hooks/post1/post1.ts',
                            'modified, staged : src/instance_api_hooks/pre1/pre1.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6184,
                    Id: '47',
                    TestName: 'Revert Pre hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_hooks/pre1/pre1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6185,
                    Id: '48',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instance_api_hooks/post1/post1.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6186,
                    Id: '49',
                    TestName: 'Revert Post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_hooks/post1/post1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6187,
                    Id: '50',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6188,
                    Id: '51',
                    TestName: 'Revert API setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6189,
                    Id: '52',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6190,
                    Id: '53',
                    TestName: 'Revert Collection setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6191,
                    Id: '54',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6192,
                    Id: '55',
                    TestName: 'Revert DB setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6193,
                    Id: '56',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                            'modified, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6194,
                    Id: '57',
                    TestName: 'Revert Schema of API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schemas/mongodb1/danny_db/danny_col.config.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6195,
                    Id: '58',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/instances/mongodb1/mongodb1.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6196,
                    Id: '59',
                    TestName: 'Revert Instance changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instances/mongodb1/mongodb1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6197,
                    Id: '60',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6198,
                    Id: '61',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Instance related added changes are delete and check for git status',
                },
                {
                    No: 6199,
                    Id: '62',
                    TestName: 'Delete Pre Post hook in the Get_all',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['prePost-danny'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['prePost-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6200,
                    Id: '63',
                    TestName: 'Delete API setting for collection \'danny_col\' and API Get_All',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['api-setting-danny'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['api-setting-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6201,
                    Id: '64',
                    TestName: 'Delete Collection setting for collection \'danny_col\'',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['col-setting-danny'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['col-setting-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6202,
                    Id: '65',
                    TestName: 'Delete Database setting for Db \'danny_db\'',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['db-setting-danny'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['db-setting-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6203,
                    Id: '66',
                    TestName: 'Delete Schema for above col \'danny_col\'',
                    Url: '/sites/schemas/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['schema-danny'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['schema-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6204,
                    Id: '67',
                    TestName: 'Delete Collection in above Database',
                    Url: '/sites/instances/danny/$id/danny_db/collections/danny_col',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['ins-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6205,
                    Id: '68',
                    TestName: 'Delete database in above instance',
                    Url: '/sites/instances/$admin_path/remove-database',
                    Method: 'post',
                    Body: {
                        instanceName: '',
                        databaseName: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.instanceName = this.temp['ins-danny'];
                        body.databaseName = "danny_db";
                    `,
                    // @formatter:on
                },
                {
                    No: 6206,
                    Id: '68A',
                    TestName: 'Get all instances and get id of mongodb1',
                    Url: '/sites/instances/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins-danny-id']=(_.find(resp.data,o=>o.name==='mongodb1'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6207,
                    Id: '68B',
                    TestName: 'Delete instance \'mongodb1\'',
                    Url: '/sites/instances/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['ins-danny-id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql(this.temp['ins-danny']);`,
                    // @formatter:on
                },
                {
                    No: 6208,
                    Id: '70',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above deleted changes',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/instance_api_hooks/post1/post1.ts',
                            'deleted, staged : src/instance_api_hooks/post1/post1.yaml',
                            'deleted, staged : src/instance_api_hooks/pre1/pre1.ts',
                            'deleted, staged : src/instance_api_hooks/pre1/pre1.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'deleted, staged : src/instances/mongodb1/mongodb1.yaml',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6209,
                    Id: '70A',
                    TestName: 'Revert the deleted instance : what follows needs it',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instances/mongodb1/mongodb1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6210,
                    Id: '70B',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/instance_api_hooks/post1/post1.ts',
                            'deleted, staged : src/instance_api_hooks/post1/post1.yaml',
                            'deleted, staged : src/instance_api_hooks/pre1/pre1.ts',
                            'deleted, staged : src/instance_api_hooks/pre1/pre1.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6211,
                    Id: '71',
                    TestName: 'Revert Pre/Post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["HOOKS:instance_api_hooks"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6212,
                    Id: '72',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6213,
                    Id: '73',
                    TestName: 'Revert DB setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/__DATABASE_SETTINGS__/__DATABASE_SETTINGS__.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6214,
                    Id: '74',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6215,
                    Id: '75',
                    TestName: 'Revert API setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/SCHEMA_GET_ALL.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6216,
                    Id: '74',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.config.ts',
                            'deleted, staged : src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6217,
                    Id: '76',
                    TestName: 'Revert Col setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/instance_api_settings/mongodb1/danny_db/danny_col/__COLLECTION_SETTINGS__.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6218,
                    Id: '77',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.config.ts',
                            'deleted, staged : src/schemas/mongodb1/danny_db/danny_col.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6219,
                    Id: '78',
                    TestName: 'Revert Schema of API GetAll changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schemas/mongodb1/danny_db/danny_col.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6220,
                    Id: '79',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6221,
                    Id: '80',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check there is not changes',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Custom API setup',
                },
                {
                    No: 6222,
                    Id: '81',
                    TestName: 'Add new custom API With pre/post hooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('gitRevertFeature');`,
                    // @formatter:on
                },
                {
                    No: 6223,
                    Id: '82',
                    TestName: 'Get git status of Danny and check we got above added custom API or not',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'added, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'added, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'added, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.yaml',
                            'added, staged : src/custom_apis/gitRevertFeature/post-hooks/post_1.ts',
                            'added, staged : src/custom_apis/gitRevertFeature/post-hooks/post_2.ts',
                            'added, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts',
                            'added, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6224,
                    Id: '83',
                    TestName: 'Revert Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/gitRevertFeature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6225,
                    Id: '84',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6226,
                    Id: '85',
                    TestName: 'Add again new custom API With pre/post hooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('gitRevertFeature');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['cus-85'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6227,
                    Id: '86',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_commit_revert_test";
                    `,
                    // @formatter:on
                },
                {
                    No: 6228,
                    Id: '87',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6229,
                    Id: '88',
                    TestName: 'Update above custom API With pre/post hooks',
                    Url: '/sites/functions/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.apiDocs = "This is docs";
                        let pre = body.versions[0].preHooks[0].hookCode;
                        body.versions[0].preHooks[0].hookCode = body.versions[0].postHooks[1].hookCode;
                        body.versions[0].preHooks[1].hookCode = pre;
                        body.versions[0].postHooks[0].hookCode = pre;
                        body.versions[0].postHooks[1].hookCode = pre;
                        body.functionBasicInfo=body.functionBasicInfo.replace('false','true');
                        body.versions[0].apiCodeStr =pre;
                        finalUrl = finalUrl + this.temp['cus-85'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('gitRevertFeature');`,
                    // @formatter:on
                },
                {
                    No: 6230,
                    Id: '89',
                    TestName: 'Get git status of Danny and check we got above Updated custom API or not',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/post-hooks/post_1.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/post-hooks/post_2.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6231,
                    Id: '90',
                    TestName: 'Revert Post-hook-1 Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/post-hooks/post_1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6232,
                    Id: '91',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/post-hooks/post_2.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6233,
                    Id: '92',
                    TestName: 'Revert Post-hook-2 Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/post-hooks/post_2.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6234,
                    Id: '92A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6235,
                    Id: '93',
                    TestName: 'Revert Pre-hook-1 Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6236,
                    Id: '93A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6237,
                    Id: '94',
                    TestName: 'Revert Pre-hook-2 Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6238,
                    Id: '94A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6239,
                    Id: '95',
                    TestName: 'Revert Version, Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/gitRevertFeature.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6240,
                    Id: '95A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6241,
                    Id: '96',
                    TestName: 'Revert Docs.json, Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6242,
                    Id: '96A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6243,
                    Id: '97',
                    TestName: 'Revert Config.ts, Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6244,
                    Id: '97A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6245,
                    Id: '99',
                    TestName: 'Delete above custom API',
                    Url: '/sites/functions/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['cus-85'];`,
                    // @formatter:on
                },
                {
                    No: 6246,
                    Id: '99A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.config.ts',
                            'deleted, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.docs.json',
                            'deleted, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.ts',
                            'deleted, staged : src/custom_apis/gitRevertFeature/gitRevertFeature.yaml',
                            'deleted, staged : src/custom_apis/gitRevertFeature/post-hooks/post_1.ts',
                            'deleted, staged : src/custom_apis/gitRevertFeature/post-hooks/post_2.ts',
                            'deleted, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_1.ts',
                            'deleted, staged : src/custom_apis/gitRevertFeature/pre-hooks/pre_2.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6247,
                    Id: '100',
                    TestName: 'Revert YAML, Custom API changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/custom_apis/gitRevertFeature/gitRevertFeature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6248,
                    Id: '100A',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'System API setup',
                },
                {
                    No: 6249,
                    Id: '101',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6250,
                    Id: '102',
                    TestName: 'Add Encrypt data system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        body.user = ST.g.devAccountDanny._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-hook-102'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6251,
                    Id: '103',
                    TestName: 'Add Encrypt data system API settings',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-setting-103'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6252,
                    Id: '104',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/system_api_hooks/post1/post1.ts',
                            'added, staged : src/system_api_hooks/post1/post1.yaml',
                            'added, staged : src/system_api_hooks/pre1/pre1.ts',
                            'added, staged : src/system_api_hooks/pre1/pre1.yaml',
                            'added, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.config.ts',
                            'added, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6253,
                    Id: '105',
                    TestName: 'Revert System API pre/post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["HOOKS:system_api_hooks"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6254,
                    Id: '106',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.config.ts',
                            'added, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6255,
                    Id: '107',
                    TestName: 'Revert System API setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6256,
                    Id: '108',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6257,
                    Id: '109',
                    TestName: 'Add again Encrypt data system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        body.user = ST.g.devAccountDanny._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-hook-102'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6258,
                    Id: '110',
                    TestName: 'Add again Encrypt data system API settings',
                    Url: '/sites/system-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-setting-103'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6259,
                    Id: '111',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_System_API";
                    `,
                    // @formatter:on
                },
                {
                    No: 6260,
                    Id: '112',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6261,
                    Id: '113',
                    TestName: 'Update Encrypt data system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.postHooks[0]._id = '63bfdf7b503bfd47ea9bad0e';
                        body.user = ST.g.devAccountDanny._id;
                        let tempD = body.postHooks[0].hookCode;
                        body.postHooks[0].hookCode = body.preHooks[0].hookCode;
                        body.preHooks[0].hookCode = tempD;
                        finalUrl = finalUrl + this.temp['sys-hook-102'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                },
                {
                    No: 6262,
                    Id: '114',
                    TestName: 'Update Encrypt data system API settings',
                    Url: '/sites/system-api-settings/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5059']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        finalUrl = finalUrl + this.temp['sys-setting-103'];
                        body.sysApiSettingCode=body.sysApiSettingCode.replace('false','true');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiId).eql('ENCRYPT_DATA');`,
                    // @formatter:on
                },
                {
                    No: 6263,
                    Id: '115',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/system_api_hooks/post1/post1.ts',
                            'modified, staged : src/system_api_hooks/pre1/pre1.ts',
                            'modified, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.config.ts',
                            'modified, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6264,
                    Id: '116',
                    TestName: 'Revert System API setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6265,
                    Id: '117',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/system_api_hooks/post1/post1.ts',
                            'modified, staged : src/system_api_hooks/pre1/pre1.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6266,
                    Id: '118',
                    TestName: 'Revert System API Pre hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/system_api_hooks/post1/post1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6267,
                    Id: '119',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/system_api_hooks/pre1/pre1.ts',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6268,
                    Id: '120',
                    TestName: 'Revert System API Post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/system_api_hooks/pre1/pre1.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6269,
                    Id: '121',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6270,
                    Id: '122',
                    TestName: 'Delete Encrypt data system API Pre/Post hooks',
                    Url: '/sites/system-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-hook-102'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-hook-102']);`,
                    // @formatter:on
                },
                {
                    No: 6271,
                    Id: '123',
                    TestName: 'Get system API settings for taking id',
                    Url: '/sites/instances/danny/system-api-list',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sys-setting-103'] = (_.find(resp.data,o=>o.systemApiId==='ENCRYPT_DATA')).systemApiSettings;`,
                    // @formatter:on
                },
                {
                    No: 6272,
                    Id: '123',
                    TestName: 'Delete Encrypt data system API settings',
                    Url: '/sites/system-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['sys-setting-103'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sys-setting-103']);`,
                    // @formatter:on
                },
                {
                    No: 6273,
                    Id: '124',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/system_api_hooks/post1/post1.ts',
                            'deleted, staged : src/system_api_hooks/post1/post1.yaml',
                            'deleted, staged : src/system_api_hooks/pre1/pre1.ts',
                            'deleted, staged : src/system_api_hooks/pre1/pre1.yaml',
                            'deleted, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.config.ts',
                            'deleted, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6274,
                    Id: '125',
                    TestName: 'Revert System API Pre/Post hook changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["HOOKS:system_api_hooks"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6275,
                    Id: '126',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.config.ts',
                            'deleted, staged : src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml',
                        ]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6276,
                    Id: '127',
                    TestName: 'Revert System API Setting changes',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/system_api_settings/ENCRYPT_DATA/ENCRYPT_DATA.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6277,
                    Id: '128',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Uitlity class setup',
                },
                {
                    No: 6278,
                    Id: '129',
                    TestName: 'Add new Utility class with multiple code versions',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Git_Revert_Feature");`,
                    // @formatter:on
                },
                {
                    No: 6279,
                    Id: '129A',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6280,
                    Id: '130',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/utility_classes/utils---Git_Revert_Feature/Git_Revert_Feature.yaml',
                            'added, staged : src/utility_classes/utils---Git_Revert_Feature/versions/-1/Git_Revert_Feature.ts',
                            'added, staged : src/utility_classes/utils---Git_Revert_Feature/versions/1.0.0/1.0.0.ts',
                            'added, staged : src/utility_classes/utils---Git_Revert_Feature/versions/2.0.0/2.0.0.ts',
                            'modified, staged : tsconfig.json',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6281,
                    Id: '131',
                    TestName: 'Revert Utility calss',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/utility_classes/utils---Git_Revert_Feature/Git_Revert_Feature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6282,
                    Id: '132',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6283,
                    Id: '133',
                    TestName: 'Add Again Utility class with multiple code versions',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Git_Revert_Feature");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['utility-133'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6284,
                    Id: '134',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_Utility_Classes";
                    `,
                    // @formatter:on
                },
                {
                    No: 6285,
                    Id: '135',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6286,
                    Id: '136',
                    TestName: 'Update Utility class with multiple code versions',
                    Url: '/sites/utility-classes/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        finalUrl = finalUrl + this.temp['utility-133'];
                        let old = body.utilityClassCode;
                        body.utilityClassCode = body.versions[0].apiCodeStr;
                        body.versions[0].apiCodeStr = old;
                        body.versions[1].apiCodeStr = old;
                        body.versions[2].apiCodeStr = old;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Git_Revert_Feature");`,
                    // @formatter:on
                },
                {
                    No: 6287,
                    Id: '137',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/utility_classes/utils---Git_Revert_Feature/versions/-1/Git_Revert_Feature.ts',
                            'modified, staged : src/utility_classes/utils---Git_Revert_Feature/versions/1.0.0/1.0.0.ts',
                            'modified, staged : src/utility_classes/utils---Git_Revert_Feature/versions/2.0.0/2.0.0.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6288,
                    Id: '137A',
                    TestName: 'Revert the code of every version of the Utility class',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/utility_classes/utils---Git_Revert_Feature/versions/-1/Git_Revert_Feature.ts", "src/utility_classes/utils---Git_Revert_Feature/versions/1.0.0/1.0.0.ts", "src/utility_classes/utils---Git_Revert_Feature/versions/2.0.0/2.0.0.ts"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6289,
                    Id: '137B',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6290,
                    Id: '140',
                    TestName: 'Delete Utility class',
                    Url: '/sites/utility-classes/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl =finalUrl + this.temp['utility-133'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['utility-133']);`,
                    // @formatter:on
                },
                {
                    No: 6291,
                    Id: '141',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/utility_classes/utils---Git_Revert_Feature/Git_Revert_Feature.yaml',
                            'deleted, staged : src/utility_classes/utils---Git_Revert_Feature/versions/-1/Git_Revert_Feature.ts',
                            'deleted, staged : src/utility_classes/utils---Git_Revert_Feature/versions/1.0.0/1.0.0.ts',
                            'deleted, staged : src/utility_classes/utils---Git_Revert_Feature/versions/2.0.0/2.0.0.ts',
                            'modified, staged : tsconfig.json',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6292,
                    Id: '142',
                    TestName: 'Revert Utility calss',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/utility_classes/utils---Git_Revert_Feature/Git_Revert_Feature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6293,
                    Id: '143',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Event setup',
                },
                {
                    No: 6294,
                    Id: '144',
                    TestName: 'Add new event',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventForGitRevertFeature");`,
                    // @formatter:on
                },
                {
                    No: 6295,
                    Id: '145',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml',
                            'added, staged : src/events/eventForGitRevertFeature/listeners/lt1/lt1.ts',
                            'added, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/-1/lt2.ts',
                            'added, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/1.0.0/1.0.0.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6296,
                    Id: '146',
                    TestName: 'Revert Event',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6297,
                    Id: '147',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6298,
                    Id: '148',
                    TestName: 'Add again event',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventForGitRevertFeature");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ev-148'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6299,
                    Id: '149',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_Event";
                    `,
                    // @formatter:on
                },
                {
                    No: 6300,
                    Id: '150',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6301,
                    Id: '151',
                    TestName: 'Update above added event',
                    Url: '/sites/am-events/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl + this.temp['ev-148'];
                        body.user = ST.g.devAccountDanny._id;
                        body.isAutomaticallyTriggerOnApiHit = false;
                        let code = body.eventListeners[0].apiCodeStr;
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].versions[0].apiCodeStr;
                        body.eventListeners[0].versions[0].apiCodeStr = code;
                        body.eventListeners[1].versions[0].apiCodeStr = code;
                        body.eventListeners[1].versions[1].apiCodeStr = code;
                        body.eventListeners[1].apiCodeStr = code;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventForGitRevertFeature");`,
                    // @formatter:on
                },
                {
                    No: 6302,
                    Id: '152',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml',
                            'modified, staged : src/events/eventForGitRevertFeature/listeners/lt1/lt1.ts',
                            'modified, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/-1/lt2.ts',
                            'modified, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/1.0.0/1.0.0.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6303,
                    Id: '153',
                    TestName: 'Revert Event',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6304,
                    Id: '154',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6305,
                    Id: '155',
                    TestName: 'Get above reverted event id to delete below',
                    Url: '/sites/am-events/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ev-148'] = (_.find(resp.data,o=>o.name==='eventForGitRevertFeature'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6306,
                    Id: '155A',
                    TestName: 'Delete above event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl + this.temp['ev-148'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['ev-148']);`,
                    // @formatter:on
                },
                {
                    No: 6307,
                    Id: '156',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml',
                            'deleted, staged : src/events/eventForGitRevertFeature/listeners/lt1/lt1.ts',
                            'deleted, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/-1/lt2.ts',
                            'deleted, staged : src/events/eventForGitRevertFeature/listeners/lt2/versions/1.0.0/1.0.0.ts',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6308,
                    Id: '157',
                    TestName: 'Revert Event',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/events/eventForGitRevertFeature/eventForGitRevertFeature.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6309,
                    Id: '158',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6311,
                    Id: '160',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6314,
                    Id: '163',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6316,
                    Id: '165',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6318,
                    Id: '167',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6324,
                    Id: '173',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6329,
                    Id: '174D',
                    TestName: 'Get git status of Danny : nothing of the rename is left',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6334,
                    Id: '177',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Log profile setup',
                },
                {
                    No: 6335,
                    Id: '178',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "revertLog";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("revertLog");`,
                    // @formatter:on
                },
                {
                    No: 6336,
                    Id: '179',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/log_profiles/revertLog/revertLog.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6337,
                    Id: '180',
                    TestName: 'Revert Log profile added',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/log_profiles/revertLog/revertLog.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6338,
                    Id: '181',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6339,
                    Id: '182',
                    TestName: 'Save again log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "revertLogAgain";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("revertLogAgain");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['rv'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6340,
                    Id: '183',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_logProfile";
                    `,
                    // @formatter:on
                },
                {
                    No: 6341,
                    Id: '184',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6342,
                    Id: '185',
                    TestName: 'Update log profile',
                    Url: '/sites/log-profile/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "revertLogAgain1";
                        finalUrl=finalUrl+this.temp['rv'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("revertLogAgain1");`,
                    // @formatter:on
                },
                {
                    No: 6343,
                    Id: '186',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/log_profiles/revertLogAgain1/revertLogAgain1.yaml',
                            'deleted, staged : src/log_profiles/revertLogAgain/revertLogAgain.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6344,
                    Id: '187',
                    TestName: 'Revert Log profile added',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/log_profiles/revertLogAgain1/revertLogAgain1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6345,
                    Id: '188',
                    TestName: 'Revert Log profile Deleted',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/log_profiles/revertLogAgain/revertLogAgain.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6346,
                    Id: '189',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6347,
                    Id: '190',
                    TestName: 'Get above log profile',
                    Url: '/sites/log-profile/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'revertLogAgain',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['rv']=(_.find(resp.data, o=>o.name==='revertLogAgain'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6348,
                    Id: '191',
                    TestName: 'Delete log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['rv'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("revertLogAgain");`,
                    // @formatter:on
                },
                {
                    No: 6349,
                    Id: '192',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/log_profiles/revertLogAgain/revertLogAgain.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6350,
                    Id: '193',
                    TestName: 'Revert Log profile Deleted',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/log_profiles/revertLogAgain/revertLogAgain.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6351,
                    Id: '194',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Database migration Setup',
                },
                {
                    No: 6352,
                    Id: '197',
                    TestName: 'Add Databases migration',
                    Url: '/sites/databases-migration',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8007']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "db_migration1";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("db_migration1");`,
                    // @formatter:on
                },
                {
                    No: 6353,
                    Id: '198',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6354,
                    Id: '199',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/database_migrations/db_migration1/db_migration1.ts',
                            'added, staged : src/database_migrations/db_migration1/db_migration1.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6355,
                    Id: '200',
                    TestName: 'Revert DB migration',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/database_migrations/db_migration1/db_migration1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6356,
                    Id: '201',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6357,
                    Id: '202',
                    TestName: 'Add again Databases migration',
                    Url: '/sites/databases-migration',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "db_migration2";
                        body.order = 1234;
                        body.dbMigrationScriptCode = "import * as T from 'types';\\nimport * as db from 'db-interfaces';\\n\\nasync function main(g: T.IAMGlobal) {\\n   return {'name': 'Bhavesh'}\\n};\\nmodule.exports = main;"
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("db_migration2");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db-migration'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6358,
                    Id: '203',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_DBMigration";
                    `,
                    // @formatter:on
                },
                {
                    No: 6359,
                    Id: '204',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6360,
                    Id: '205',
                    TestName: 'Update Databases migration',
                    Url: '/sites/databases-migration/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5045']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "db_migration2";
                        body.order = 1234;
                        body.label = "db_migration2";
                        body.dbMigrationScriptCode = "import * as T from 'types';\\nimport * as db from 'db-interfaces';\\n\\nasync function main(g: T.IAMGlobal) {\\n   return {'name': 'Bhavesh'}\\n};\\nmodule.exports = main;";
                        finalUrl=finalUrl+this.temp['db-migration'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.label).eql("db_migration2");`,
                    // @formatter:on
                },
                {
                    No: 6361,
                    Id: '206',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/database_migrations/db_migration2/db_migration2.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6362,
                    Id: '207',
                    TestName: 'Revert DB migration',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/database_migrations/db_migration2/db_migration2.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6363,
                    Id: '209',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6364,
                    Id: '210',
                    TestName: 'Get above added DB migration',
                    Url: '/sites/databases-migration/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'db_migration2',
                        },
                        select: {},
                        sort: {
                            order: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db-migration'] = (_.find(resp.data, o=>o.name==="db_migration2"))._id;`,
                    // @formatter:on
                },
                {
                    No: 6365,
                    Id: '211',
                    TestName: 'Delete Databases migration',
                    Url: '/sites/databases-migration/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['db-migration'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['db-migration']);`,
                    // @formatter:on
                },
                {
                    No: 6366,
                    Id: '212',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/database_migrations/db_migration2/db_migration2.ts',
                            'deleted, staged : src/database_migrations/db_migration2/db_migration2.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6367,
                    Id: '213',
                    TestName: 'Revert DB migration',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/database_migrations/db_migration2/db_migration2.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6368,
                    Id: '214',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Sandbox user setting Setup',
                },
                {
                    No: 6369,
                    Id: '215',
                    TestName: 'Update sandbox settings',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6054']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny._id);`,
                    // @formatter:on
                },
                {
                    No: 6370,
                    Id: '216',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6371,
                    Id: '217',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : package.json',
                            'modified, staged : src/admin_user/data.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6372,
                    Id: '218',
                    TestName: 'Revert Sandbox setting',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/admin_user/data.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6373,
                    Id: '220',
                    TestName: 'SLEEP 2000',
                },
                {
                    No: 6374,
                    Id: '221',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Group Setup',
                },
                {
                    No: 6375,
                    Id: '222',
                    TestName: 'Add new group',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "groupRV";
                    `,
                    // @formatter:on
                },
                {
                    No: 6376,
                    Id: '223',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6377,
                    Id: '224',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/groups/groupRV/groupRV.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6378,
                    Id: '225',
                    TestName: 'Revert Group',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/groups/groupRV/groupRV.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6379,
                    Id: '226',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6380,
                    Id: '227',
                    TestName: 'Add again a group',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "groupRV1";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groupRV']=resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6381,
                    Id: '228',
                    TestName: 'SLEEP 500',
                },
                {
                    No: 6382,
                    Id: '229',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_Group";
                    `,
                    // @formatter:on
                },
                {
                    No: 6383,
                    Id: '230',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6384,
                    Id: '231',
                    TestName: 'Update above group',
                    Url: '/sites/groups/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = "groupRV2";
                        body.apisRegex.allInstances = false;
                        finalUrl=finalUrl+this.temp['groupRV'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6385,
                    Id: '232',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/groups/groupRV2/groupRV2.yaml',
                            'deleted, staged : src/groups/groupRV1/groupRV1.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6386,
                    Id: '233',
                    TestName: 'Revert Group',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/groups/groupRV2/groupRV2.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6387,
                    Id: '234',
                    TestName: 'Revert Group',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/groups/groupRV1/groupRV1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6388,
                    Id: '235',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6389,
                    Id: '236',
                    TestName: 'Get above added group',
                    Url: '/sites/groups/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'groupRV1',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['groupRV']= (_.find(resp.data, o=>o.name==='groupRV1'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6390,
                    Id: '237',
                    TestName: 'Delete above group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['groupRV'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['groupRV']);`,
                    // @formatter:on
                },
                {
                    No: 6391,
                    Id: '238',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/groups/groupRV1/groupRV1.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6392,
                    Id: '239',
                    TestName: 'Revert Group',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/groups/groupRV1/groupRV1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6393,
                    Id: '240',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'API user Setup',
                },
                {
                    No: 6394,
                    Id: '241',
                    TestName: 'Add Api user permission',
                    Url: '/sites/api-users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'Gannu';
                        body.username = 'Gannu111';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Gannu");`,
                    // @formatter:on
                },
                {
                    No: 6395,
                    Id: '242',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6396,
                    Id: '243',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/Gannu/Gannu.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6397,
                    Id: '244',
                    TestName: 'Revert API User',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/api_users/Gannu/Gannu.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6398,
                    Id: '245',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6399,
                    Id: '246',
                    TestName: 'Add again Api user permission',
                    Url: '/sites/api-users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'Gannu';
                        body.username = 'Gannu111';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Gannu");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-user'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6400,
                    Id: '247',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_APIUser";
                    `,
                    // @formatter:on
                },
                {
                    No: 6401,
                    Id: '248',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6402,
                    Id: '249',
                    TestName: 'Update above Api user permission',
                    Url: '/sites/api-users/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'Gannu1'; body.username = 'Gannu1';
                        finalUrl=finalUrl+this.temp['api-user'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Gannu1");`,
                    // @formatter:on
                },
                {
                    No: 6403,
                    Id: '250',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/api_users/Gannu1/Gannu1.yaml',
                            'deleted, staged : src/api_users/Gannu/Gannu.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6404,
                    Id: '251',
                    TestName: 'Revert API User',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/api_users/Gannu1/Gannu1.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6405,
                    Id: '252',
                    TestName: 'Revert API User',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/api_users/Gannu/Gannu.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6406,
                    Id: '253',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6407,
                    Id: '254',
                    TestName: 'Get above API user',
                    Url: '/sites/api-users/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'Gannu',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-user'] = (_.find(resp.data, o=>o.name==='Gannu'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6408,
                    Id: '255',
                    TestName: 'Delete above Api user permission',
                    Url: '/sites/api-users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['api-user'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['api-user']);`,
                    // @formatter:on
                },
                {
                    No: 6409,
                    Id: '256',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/api_users/Gannu/Gannu.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6410,
                    Id: '257',
                    TestName: 'Revert API User',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/api_users/Gannu/Gannu.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6411,
                    Id: '258',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    TestName: 'Schedulers Setup',
                },
                {
                    No: 6412,
                    Id: '264',
                    TestName: 'Add new Scheduler \'sch_11\'',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'sch_11';
                        body.label = 'sch_11';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('sch_11');`,
                    // @formatter:on
                },
                {
                    No: 6413,
                    Id: '265',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'added, staged : src/schedulers/sch_11/sch_11.ts',
                            'added, staged : src/schedulers/sch_11/sch_11.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6414,
                    Id: '266',
                    TestName: 'Revert Scheduler',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schedulers/sch_11/sch_11.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6415,
                    Id: '267',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6416,
                    Id: '268',
                    TestName: 'Add again Scheduler \'sch_11\'',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'sch_11';
                        body.label = 'sch_11';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('sch_11');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sch_11'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6417,
                    Id: '269',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body.commitMessage = "Danny_Scheduler";
                    `,
                    // @formatter:on
                },
                {
                    No: 6418,
                    Id: '270',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6419,
                    Id: '271',
                    TestName: 'Update Scheduler \'sch_11\'',
                    Url: '/sites/schedulers/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id.toString();
                        body.name = 'sch_11';
                        body.label = 'sch_12';
                        body.intervalArr[0].active = false;
                        finalUrl=finalUrl+this.temp['sch_11'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.intervalArr[0].active).eql(false);`,
                    // @formatter:on
                },
                {
                    No: 6420,
                    Id: '272',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'modified, staged : src/schedulers/sch_11/sch_11.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6421,
                    Id: '273',
                    TestName: 'Revert Scheduler',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schedulers/sch_11/sch_11.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6422,
                    Id: '274',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6423,
                    Id: '275',
                    TestName: 'Get above added scheduler',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'sch_11',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sch_11']=(_.find(resp.data, o=>o.name==='sch_11'))._id;`,
                    // @formatter:on
                },
                {
                    No: 6424,
                    Id: '276',
                    TestName: 'Delete Scheduler \'sch_11\'',
                    Url: '/sites/schedulers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['sch_11'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sch_11']);`,
                    // @formatter:on
                },
                {
                    No: 6425,
                    Id: '277',
                    TestName: 'Get git status of Danny and check, should we got above changes?',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(ST.ML.m.GitServerTestUtils.changes(resp.data)).eql([
                            'deleted, staged : src/schedulers/sch_11/sch_11.ts',
                            'deleted, staged : src/schedulers/sch_11/sch_11.yaml',
                        ]);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['gitStatus'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 6426,
                    Id: '278',
                    TestName: 'Revert Scheduler',
                    Url: '/sites/git/$admin_path/revert-git-changes',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);
                        body = ST.ML.m.GitServerTestUtils.picks(this.temp['gitStatus'], ["src/schedulers/sch_11/sch_11.yaml"]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6427,
                    Id: '279',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above reverted should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6428,
                    Id: '280',
                    TestName: 'Get above added scheduler',
                    Url: '/sites/schedulers/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                            name: 'sch_11',
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sch_11']=(_.find(resp.data, o=>o.name==='sch_11'))._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Developer account Setup',
                },
                {
                    No: 6429,
                    Id: '314',
                    TestName: 'Select \'br_danny_2\' branch in \'John\' user',
                    Url: '/sites/users/$admin_path',
                    Method: 'put',
                    Body: {
                        gitBranch: 'br_danny_2',
                    },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn._id);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.gitBranch).eql('br_danny_2');`,
                    // @formatter:on
                },
                {
                    No: 6430,
                    Id: '315',
                    TestName: 'Commit in \'br_danny_2\' branch',
                    Url: '/sites/git/$admin_path/commit-changes-to-branch',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6431,
                    Id: '316',
                    TestName: 'Add new developer account',
                    Url: '/sites/users',
                    Body: {
                        name: 'Don',
                        email: 'asdddf@asdf.com',
                        apiPath: 'don',
                        password: 'U2FsdGVkX1/HkjdPCJnpOIj1Xs2+pUn7cqunPoePcw4=',
                        user: '',
                        userType: 'DEVELOPER',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUserJohn._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Don");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['don'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6432,
                    Id: '317',
                    TestName: 'Get git status of Danny \'br_danny_2\' branch and check above added should be not there',
                    Url: '/sites/git/$admin_path/get-git-status',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 6433,
                    Id: '318',
                    TestName: 'Delete above developer account',
                    Url: '/sites/users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['don'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['don']);`,
                    // @formatter:on
                },
                {
                    No: 6434,
                    Id: '319',
                    TestName: 'Delete above added Scheduler \'sch_11\'',
                    Url: '/sites/schedulers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['sch_11'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['sch_11']);`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'TICKET_582',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 6435,
                    Id: '1',
                    TestName: 'Create new secret for John user',
                    Url: '/sites/secrets',
                    Body: {
                        isDefault: true,
                        keysCode: '',
                        name: 'johnSecret',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.keysCode =  ST.g.secretS3KeysCode;
                        body.user = ST.g.adminUserJohn._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['new-secret-john'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6436,
                    Id: '2',
                    TestName: 'Create new instance in John Admin user',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = "mongodb";
                        body.label = "mongodb";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins-john'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6437,
                    Id: '3',
                    TestName: 'Create new instance in Danny Developer user',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.name = "mongodb";
                        body.label = "mongodb";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6438,
                    Id: '4',
                    TestName: 'Create new instance in Kevin Developer user : a new account has a sample instance mongodb',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6020']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountKevin._id;
                        body.name = "mongodb_kevin";
                        body.label = "mongodb_kevin";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("mongodb_kevin");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ins-kevin'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'John user add logs',
                },
                {
                    No: 6439,
                    Id: '5',
                    TestName: 'Get all database to add in log profile',
                    Url: '/sites/instances/$admin_path/get-databases',
                    Body: { instanceIds: [] },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceIds.push(this.temp['ins-john']);
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['db-arr'] = [];
                        for (let item of resp.data[0]) {this.temp['db-arr'].push(item._id);}
                    `,
                    // @formatter:on
                },
                {
                    No: 6440,
                    Id: '6',
                    TestName: 'Get all collection to add in log profile',
                    Url: '/sites/instances/$admin_path/get-collections',
                    Body: [
                        {
                            instanceName: 'mongodb',
                            database: 'inventory',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                                                finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['col-arr'] = [];
                        for (let item of resp.data[0]) {this.temp['col-arr'].push(item._id);}
                    `,
                    // @formatter:on
                },
                {
                    No: 6441,
                    Id: '7',
                    TestName: 'Get all API list to add in log profile',
                    Url: '/sites/instances/$admin_path/instance-api-list',
                    Body: [
                        {
                            name: 'customers',
                            instanceName: 'mongodb',
                            databaseName: 'inventory',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['api-arr'] = [];
                        for (let item of resp.data) {this.temp['api-arr'].push(item._id);}
                    `,
                    // @formatter:on
                },
                {
                    No: 6442,
                    Id: '8',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUserJohn._id;
                        body.name = "log_profile_john";
                        body.isDefault = true;
                        body.apisRegex.allInstances = false;
                        body.queryParams.instanceNames = ['mongodb'];
                        body.queryParams.databaseNames = ['mongodb:inventory'];
                        body.queryParams.collectionNames = ['mongodb:inventory:customers'];
                        body.apisRegex.allInstanceApis = true;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("log_profile_john");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['log-profile-john'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6443,
                    Id: '9',
                    TestName: 'Get token of \'Default\' API user of JOHN admin user',
                    Url: '/system-api/$admin_path/token',
                    Body: {
                        u: 'git_tests',
                        p: '12345',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `await ST.ML.m.GitServerTestUtils.ensureApiUser(ST.g.adminUserJohn); finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['api-john-token'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 6444,
                    Id: '10',
                    TestName: 'Hit GEN_Get_all and check logs',
                    Method: 'get',
                    Headers: {
                        'x-am-authorization': '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('schema', "gen");
                        finalUrl = finalUrl.replace('test', ST.g.adminUserJohn.apiPath);
                        this.temp.token = testGlobals.token;
                        testGlobals.token = '';
                        test.Headers['x-am-authorization'] = this.temp['api-john-token'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `testGlobals.token = this.temp.token;`,
                    // @formatter:on
                },
                {
                    No: 6445,
                    Id: '11',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6446,
                    Id: '12',
                    TestName: 'Check logs',
                    Url: '/sites/logs/query',
                    Body: {
                        find: {
                            user: '',
                        },
                        select: {},
                        sort: {
                            _id: -1,
                        },
                        limit: 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUserJohn._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        this.temp['j-ins'] = _.find(resp.data, o=> (o.category === "INSTANCES" && o.user === ST.g.adminUserJohn._id));
                        expect(this.temp['j-ins'].instanceApiName).eql("GEN_GET_ALL");
                        this.temp['j-sys'] = _.find(resp.data, o=> (o.category === "SYSTEM_APIS" && o.user === ST.g.adminUserJohn._id));
                        expect(this.temp['j-sys'].systemApiName).eql("Get token");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Danny user add logs',
                },
                {
                    No: 6447,
                    Id: '13',
                    TestName: '\'Danny\', add new custom API With pre/post hooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountDanny._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('customApiSample');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['danny-custom'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6448,
                    Id: '14',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountDanny._id;
                        body.name = "log_profile_danny";
                        body.isDefault = true;
                        body.apisRegex.allCustomApis = false;
                        body.queryParams.customApiNames.push('customApiSample');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("log_profile_danny");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['log-profile-danny'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6449,
                    Id: '15',
                    TestName: 'Call above custom API',
                    Url: '/custom-api/$admin_path/customApiSample',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountDanny.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6450,
                    Id: '16',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6451,
                    Id: '17',
                    TestName: 'Check logs',
                    Url: '/sites/logs/query',
                    Body: {
                        find: {
                            user: '',
                        },
                        select: {},
                        sort: {
                            _id: -1,
                        },
                        limit: 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        this.temp['d-cus'] = _.find(resp.data, o=> (o.category === "CUSTOM_APIS" && o.user === ST.g.devAccountDanny._id));
                        expect(this.temp['d-cus'].customApiName).eql("customApiSample");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Kevin user add logs',
                },
                {
                    No: 6452,
                    Id: '18',
                    TestName: '\'Kevin\', add new custom API With pre/post hooks',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body6').default['6021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.devAccountKevin._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('customApiSample');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['kevin-custom'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6453,
                    Id: '19',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body5').default['5044']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.devAccountKevin._id;
                        body.name = "log_profile_kevin";
                        body.isDefault = true;
                        body.apisRegex.allCustomApis = false;
                        body.queryParams.customApiNames.push('customApiSample');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("log_profile_kevin");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['log-profile-kevin'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6454,
                    Id: '20',
                    TestName: 'Call above custom API',
                    Url: '/custom-api/$admin_path/customApiSample',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.devAccountKevin.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6455,
                    Id: '21',
                    TestName: 'SLEEP 1000',
                },
                {
                    No: 6456,
                    Id: '22',
                    TestName: 'Check logs',
                    Url: '/sites/logs/query',
                    Body: {
                        find: {
                            user: '',
                        },
                        select: {},
                        sort: {
                            _id: -1,
                        },
                        limit: 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        this.temp['k-cus'] = _.find(resp.data, o=> (o.category === "CUSTOM_APIS" && o.user === ST.g.devAccountKevin._id));
                        expect(this.temp['k-cus'].customApiName).eql("customApiSample");
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Get secrets for Danny and Kevin',
                },
                {
                    No: 6457,
                    Id: '23',
                    TestName: 'Get secrets for Danny',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountDanny._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['danny-secrets'] = [];
                        for (let item of resp.data) {
                            this.temp['danny-secrets'].push(item._id);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6458,
                    Id: '24',
                    TestName: 'Get secrets for Kevin',
                    Url: '/sites/secrets/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                        select: {},
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.devAccountKevin._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['kevin-secrets'] = [];
                        for (let item of resp.data) {
                            this.temp['kevin-secrets'].push(item._id);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6459,
                    Id: '24.1',
                    TestName: 'Before the delete : read instances from Database : there are instance of John, Danny or Kevin',
                    Url: '/sites/instances/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [this.temp['ins-john'], this.temp['ins-kevin'], this.temp['ins-danny']] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6460,
                    Id: '24.2',
                    TestName: 'Before the delete : read Logs from Database : there are log of John, Danny or Kevin',
                    Url: '/sites/logs/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [this.temp['j-ins']._id, this.temp['j-sys']._id, this.temp['d-cus']._id, this.temp['k-cus']._id] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6461,
                    Id: '24.3',
                    TestName: 'Before the delete : read secrets from Database : there are secrets of John, Danny or Kevin',
                    Url: '/sites/secrets/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6462,
                    Id: '24.4',
                    TestName: 'Before the delete : read log_profile from Database : there are log_profile of John, Danny or Kevin',
                    Url: '/sites/log-profile/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6463,
                    Id: '24.5',
                    TestName: 'Before the delete : read all custom_api from Database : there are custom_api of John, Danny or Kevin',
                    Url: '/sites/functions/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6464,
                    Id: '24.6',
                    TestName: 'Before the delete : read all users from Database : there are users of John, Danny or Kevin',
                    Url: '/sites/users/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 6465,
                    Id: '25',
                    TestName: 'Delete John Admin user and associated developer accounts like Danny and Kevin should be delete with them associated data',
                    Url: '/sites/users/$admin_path',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUserJohn._id.toString());`,
                    // @formatter:on
                },
                {
                    TestName: 'Now test added secrets, instances & logs',
                },
                {
                    No: 6466,
                    Id: '26',
                    TestName: 'Check instances from Database and check if there any instance of John, Danny or Kevin',
                    Url: '/sites/instances/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [this.temp['ins-john'], this.temp['ins-kevin'], this.temp['ins-danny']] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 6467,
                    Id: '27',
                    TestName: 'Check Logs from Database and check if there any log of John, Danny or Kevin',
                    Url: '/sites/logs/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [this.temp['j-ins']._id, this.temp['j-sys']._id, this.temp['d-cus']._id, this.temp['k-cus']._id] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(0);`,
                    // @formatter:on
                },
                {
                    No: 6468,
                    Id: '28',
                    TestName: 'Check secrets from Database and check if there any secrets of John, Danny or Kevin',
                    Url: '/sites/secrets/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item._id === this.temp['new-secret-john']).to.be.false;
                            for (let sec of this.temp['danny-secrets']) {
                                expect(item._id === sec).to.be.false;
                            }
                            for (let sec of this.temp['kevin-secrets']) {
                                expect(item._id === sec).to.be.false;
                            }
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6469,
                    Id: '29',
                    TestName: 'Check log_profile from Database and check if there any log_profile of John, Danny or Kevin',
                    Url: '/sites/log-profile/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item._id === this.temp['log-profile-kevin']).to.be.false;
                            expect(item._id === this.temp['log-profile-danny']).to.be.false;
                            expect(item._id === this.temp['log-profile-john']).to.be.false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6470,
                    Id: '30',
                    TestName: 'Get all custom_api from Database and check if there any custom_api of John, Danny or Kevin',
                    Url: '/sites/functions/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { user: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item._id === this.temp['kevin-custom']).to.be.false;
                            expect(item._id === this.temp['danny-custom']).to.be.false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6471,
                    Id: '31',
                    TestName: 'Get all users from Database and check if there any users of John, Danny or Kevin',
                    Url: '/sites/users/query',
                    Method: 'post',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = { find: { _id: { $in: [String(ST.g.devAccountDanny._id), String(ST.g.devAccountKevin._id), String(ST.g.adminUserJohn._id)] } } };
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item._id === ST.g.devAccountDanny._id).to.be.false;
                            expect(item._id === ST.g.devAccountKevin._id).to.be.false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 6472,
                    Id: '32',
                    TestName: 'The accounts leave the remote of this sheet, which stops',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        await ST.ML.m.GitServerTestUtils.disconnect(ST.g.adminUser);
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
            tests: [],
        },
    ],
};

export default data;
