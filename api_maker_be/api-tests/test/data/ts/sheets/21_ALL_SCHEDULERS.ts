import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'ALL SCHEDULERS',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
        run: {
            COMMON: [],
            NEGATIVE_TESTING: [],
        },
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
                    No: 3640,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Save mysql Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1013']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.schedulerCode = body.schedulerCode.replace('$instance','mysql_8');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("myScheduler");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['myScheduler_Id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3641,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Get mysql Scheduler',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myScheduler_Id']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('myScheduler');`,
                    // @formatter:on
                },
                {
                    No: 3642,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Update above mysql Scheduler',
                    Url: '/sites/schedulers/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myScheduler_Id']);
                        body.versions[0].apiCodeStr = body.versions[0].apiCodeStr.replace('$instance','mysql_8');
                        body.versions[0].apiCodeStrJS = body.versions[0].apiCodeStrJS.replace('$instance','mysql_8');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myScheduler_Id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3643,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'Add API Settings',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['countriId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3644,
                    Id: '5',
                    Doc: 'NA',
                    TestName: 'Update API Settings',
                    Url: '/sites/instance-api-settings/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mysql_8.name;
                        finalUrl = finalUrl.replace('$admin_path', this.temp['countriId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3645,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'There is no API which starts a scheduler by hand any more : it runs on its interval',
                    Url: '/sites/schedulers/test/start-scheduler-now',
                    Body: {
                        id: '',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Method not allowed.');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = this.temp['myScheduler_Id'];`,
                    // @formatter:on
                },
                {
                    No: 3646,
                    Id: '7',
                    Doc: 'NA',
                    TestName: 'SLEEP 3000',
                },
                {
                    No: 3647,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Check Saved Data By Scheduler',
                    // The scheduler runs every five seconds : the check is repeated until its row is there.
                    RetryTillMillis: 30000,
                    Url: '/schema/$admin_path/inventory/countries',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath + '/mysql_8');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let success = "F";
                        resp.data.forEach((res) => {
                              // The schema of the table writes the names of countries in capitals.
                              if(String(res.country_name).toUpperCase() === "CHINA") {
                                  success = "T";
                              }
                        })
                        expect(success).eql("T");
                    `,
                    // @formatter:on
                },
                {
                    No: 3653,
                    Id: '14',
                    Doc: 'NA',
                    TestName: 'Save postgresql Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.schedulerCode = body.schedulerCode.replace('$instance','postgresql');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("myScheduler2");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['myScheduler_Id2'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3654,
                    Id: '15',
                    Doc: 'NA',
                    TestName: 'Update above postgresql Scheduler',
                    Url: '/sites/schedulers/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myScheduler_Id2']);
                        body.versions[0].apiCodeStr = body.versions[0].apiCodeStr.replace('$instance','postgresql');
                        body.versions[0].apiCodeStrJS = body.versions[0].apiCodeStrJS.replace('$instance','postgresql');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myScheduler_Id2']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3655,
                    Id: '16',
                    Doc: 'NA',
                    TestName: 'Add API Settings',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.postgresql.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['countriId2'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3656,
                    Id: '17',
                    Doc: 'NA',
                    TestName: 'Update API Settings',
                    Url: '/sites/instance-api-settings/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['countriId2']);
                        body.instanceName = ST.g.instances.postgresql.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.acknowledged).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 3657,
                    Id: '18',
                    Doc: 'NA',
                    TestName: 'There is no API which starts a scheduler by hand any more : it runs on its interval',
                    Url: '/sites/schedulers/test/start-scheduler-now',
                    Body: {
                        id: '',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Method not allowed.');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = this.temp['myScheduler_Id2'];`,
                    // @formatter:on
                },
                {
                    No: 3658,
                    Id: '19',
                    Doc: 'NA',
                    TestName: 'SLEEP 5000',
                },
                {
                    No: 3659,
                    Id: '20',
                    Doc: 'NA',
                    TestName: 'Check Saved Data By Scheduler',
                    // The scheduler runs every five seconds : the check is repeated until its row is there.
                    RetryTillMillis: 30000,
                    Url: '/schema/$admin_path/inventory/countries',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath + '/postgresql');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let success = "F";
                        resp.data.forEach((res) => {
                              // The schema of the table writes the names of countries in capitals.
                              if(String(res.country_name).toUpperCase() === "PAKISTAN") {
                                  success = "T";
                              }
                        })
                        expect(success).eql("T");
                    `,
                    // @formatter:on
                },
                {
                    No: 3660,
                    Id: '21',
                    Doc: 'NA',
                    TestName: 'Update above mariadb Scheduler',
                    Url: '/sites/schedulers/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myScheduler_Id']);
                        body.versions[0].apiCodeStr = body.versions[0].apiCodeStr.replace('$instance','mariadb');
                        body.versions[0].apiCodeStrJS = body.versions[0].apiCodeStrJS.replace('$instance','mariadb');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myScheduler_Id']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3661,
                    Id: '22',
                    Doc: 'NA',
                    TestName: 'Update API Settings',
                    Url: '/sites/instance-api-settings/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.instanceName = ST.g.instances.mariadb.name;
                        finalUrl = finalUrl.replace('$admin_path', this.temp['countriId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3662,
                    Id: '23',
                    Doc: 'NA',
                    TestName: 'There is no API which starts a scheduler by hand any more : it runs on its interval',
                    Url: '/sites/schedulers/test/start-scheduler-now',
                    Body: {
                        id: '',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Method not allowed.');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = this.temp['myScheduler_Id'];`,
                    // @formatter:on
                },
                {
                    No: 3663,
                    Id: '24',
                    Doc: 'NA',
                    TestName: 'SLEEP 5000',
                },
                {
                    No: 3664,
                    Id: '25',
                    Doc: 'NA',
                    TestName: 'Check Saved Data By Scheduler',
                    // The scheduler runs every five seconds : the check is repeated until its row is there.
                    RetryTillMillis: 30000,
                    Url: '/schema/$admin_path/inventory/countries',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath + '/mariadb');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let success = "F";
                        resp.data.forEach((res) => {
                              // The schema of the table writes the names of countries in capitals.
                              if(String(res.country_name).toUpperCase() === "CHINA") {
                                  success = "T";
                              }
                        })
                        expect(success).eql("T");
                    `,
                    // @formatter:on
                },
                {
                    No: 3670,
                    Id: '31',
                    Doc: 'NA',
                    TestName: 'Update above Mongodb Scheduler',
                    Url: '/sites/schedulers/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myScheduler_Id2']);
                        body.versions[0].apiCodeStr = body.versions[0].apiCodeStr.replace('$instance','mongodb');
                        body.versions[0].apiCodeStrJS = body.versions[0].apiCodeStrJS.replace('$instance','mongodb');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myScheduler_Id2']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3671,
                    Id: '32',
                    Doc: 'NA',
                    TestName: 'Update API Settings',
                    Url: '/sites/instance-api-settings/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['countriId2']);
                        body.instanceName = ST.g.instances.mongodb.name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.acknowledged).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 3672,
                    Id: '33',
                    Doc: 'NA',
                    TestName: 'There is no API which starts a scheduler by hand any more : it runs on its interval',
                    Url: '/sites/schedulers/test/start-scheduler-now',
                    Body: {
                        id: '',
                    },
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Method not allowed.');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.id = this.temp['myScheduler_Id2'];`,
                    // @formatter:on
                },
                {
                    No: 3673,
                    Id: '34',
                    Doc: 'NA',
                    TestName: 'SLEEP 5000',
                },
                {
                    No: 3674,
                    Id: '35',
                    Doc: 'NA',
                    TestName: 'Check Saved Data By Scheduler',
                    // The scheduler runs every five seconds : the check is repeated until its row is there.
                    RetryTillMillis: 30000,
                    Url: '/schema/$admin_path/inventory/countries',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath + '/mongodb');
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let success = "F";
                        resp.data.forEach((res) => {
                              // The schema of the table writes the names of countries in capitals.
                              if(String(res.country_name).toUpperCase() === "PAKISTAN") {
                                  success = "T";
                              }
                        })
                        expect(success).eql("T");
                    `,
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
            tests: [
                {
                    No: 3675,
                    Id: '1',
                    TestName: 'Save mysql Scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1013']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.name = 'mySql_Schedul_negative';
                        body.label = 'mySql_Schedul_negative';
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('mySql_Schedul_negative');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schedulerId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3676,
                    Id: '2',
                    TestName: 'Please provide scheduler name.',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1014']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide scheduler name.");`,
                    // @formatter:on
                },
                {
                    No: 3677,
                    Id: '3',
                    TestName: 'A scheduler without a label is saved : the label is not asked for any more',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1015']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('mySql_Scheduler');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schedulerNoLabelId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 4200,
                    Id: '3.1',
                    TestName: 'The scheduler without a label is removed',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerNoLabelId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['schedulerNoLabelId']);`,
                    // @formatter:on
                },
                {
                    No: 3678,
                    Id: '4',
                    TestName: 'Please provide unique name.',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1013']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.name = 'mySql_Schedul_negative';
                        body.label = 'mySql_Schedul_negative';
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide unique name.");`,
                    // @formatter:on
                },
                {
                    No: 3679,
                    Id: '5',
                    TestName: 'A scheduler without its code is refused : today by an error of JavaScript and not by a message (the same on Node.js)',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1016']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('obj.versions is not iterable');`,
                    // @formatter:on
                },
                {
                    No: 3680,
                    Id: '6',
                    TestName: 'Method not allowed. [URL Invalid]',
                    Url: '/sites/schedulers-Jigar',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1017']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Method not allowed.");`,
                    // @formatter:on
                },
                {
                    No: 3681,
                    Id: '7',
                    TestName: 'Method not allowed. [Method Invalid]',
                    Url: '/sites/schedulers',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1017']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Method not allowed.");`,
                    // @formatter:on
                },
                {
                    No: 3682,
                    Id: '8',
                    TestName: 'Cast to ObjectId failed.',
                    Url: '/sites/schedulers/JIGAR',
                    Method: 'DELETE',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1017']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Cast to ObjectId failed for value \\"JIGAR\\" (type string) at path \\"_id\\" for model \\"am_schedulers\\"");`,
                    // @formatter:on
                },
                {
                    No: 3683,
                    Id: '9',
                    TestName: 'A method HTTP has not (SELECT) is a client error : the request reaches no route',
                    Url: '/sites/schedulers',
                    Method: 'SELECT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1017']();`,
                    // @formatter:on
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.error).eql('Bad Request'); expect(resp.message).eql('Client Error'); expect(resp.statusCode).eql(400); expect(resp.success).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 3684,
                    Id: '10',
                    TestName: 'Delete mysql Scheduler',
                    Url: '/sites/schedulers/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['schedulerId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['schedulerId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['schedulerId'];`,
                    // @formatter:on
                },
                {
                    No: 3685,
                    Id: '11',
                    TestName: 'Please Provide Interval.',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1055']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please Provide Interval.");`,
                    // @formatter:on
                },
                {
                    No: 3686,
                    Id: '12',
                    TestName: 'Please specify at least one Active Interval.',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1056']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please Provide Interval.");`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
