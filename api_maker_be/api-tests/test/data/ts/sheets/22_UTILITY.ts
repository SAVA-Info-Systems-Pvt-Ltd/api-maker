import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'UTILITY',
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
                    No: 1672,
                    Id: '1',
                    TestName: 'Save new Utility class',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4005']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("OneeUtility");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['u_class_1'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1673,
                    Id: '1A',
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
                    No: 1674,
                    Id: '2',
                    TestName: 'Save new custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1037']();`,
                    // @formatter:on
                    Headers: {
                        'x-am-sandbox-timeout': 50000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ca1");`,
                    // @formatter:on
                },
                {
                    No: 1675,
                    Id: '3',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/ca1',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.result).eql(30);`,
                    // @formatter:on
                },
                {
                    No: 1676,
                    Id: '4',
                    TestName: 'Delete above Utility class',
                    Url: '/sites/utility-classes/$class_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$class_id', this.temp['u_class_1']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['u_class_1'];`,
                    // @formatter:on
                },
                {
                    TestName: '8,9,10,11 for ticket 295 activateVersion.utilityClass',
                },
                {
                    No: 1681,
                    Id: '8',
                    TestName: 'Save new Utility class with versions and active one of them activateVersion.utilityClass',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("VersionCheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['u_class_8'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1682,
                    Id: '9',
                    TestName: 'Change Utility class active version to test case-no:10,11,12,13,14',
                    Url: '/sites/utility-classes/$u_class_8?select=_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$u_class_8', this.temp['u_class_8']);
                        for (let iteam of body.versions) {
                            if (iteam.version === '1.0.1') iteam.isActive=true;
                            else iteam.isActive = false;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['u_class_8']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['u_class_8'];`,
                    // @formatter:on
                },
                {
                    No: 1683,
                    Id: '11',
                    TestName: 'Get all utility-classes and check the above utility class active version',
                    Url: '/sites/utility-classes/query',
                    Body: {
                        find: {
                            user: '5d1b71821198582538bd1986',
                            active: true,
                        },
                        select: {
                            name: 1,
                            user: 1,
                            active: 1,
                            versions: 1,
                            utilityClassCode: 1,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                                            if (res.name === 'VersionCheck') {
                                                res.versions.forEach((ve)=>{
                                                    if (ve.isActive === true) {expect(ve.version).eql("1.0.1")};
                                                });
                                            }
                                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '12,13,14 for ticket 295 activateVersion.customApi',
                },
                {
                    No: 1684,
                    Id: '12',
                    TestName: 'Save new custom API with versions',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("versionActive");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['custom_api'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1685,
                    Id: '12A',
                    TestName: 'Change custom API version',
                    Url: '/sites/functions/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1051']();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['custom_api']);
                        for (let item of body.versions) {
                            if (item.version === "1.0.1") item.isActive=true;
                            else item.isActive = false;
                        }
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['custom_api'];`,
                    // @formatter:on
                },
                {
                    No: 1686,
                    Id: '14',
                    TestName: 'Get all custom APIs and check above version active',
                    Url: '/sites/functions/$admin_path/custom-api-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                          if (res.name === 'versionActive') {
                            res.codeVersions.forEach((ve)=>{
                              if (ve.isActive === true) expect(ve.version).eql("1.0.1");
                            });
                          }
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '15,16,17,18 for ticket 295 activateVersion.scheduler',
                },
                {
                    No: 1687,
                    Id: '15',
                    TestName: 'Save new scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1053']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schld_id_15'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1688,
                    Id: '16',
                    TestName: 'Change active version of scheduler',
                    Url: '/sites/schedulers/$schld_id?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1053']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        for (let item of body.versions) {
                            if (item.version === "1.0.0") item.isActive=true;
                            else item.isActive = false;
                        }
                        finalUrl = finalUrl.replace('$schld_id', this.temp['schld_id_15']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['schld_id_15']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['schld_id_15'];`,
                    // @formatter:on
                },
                {
                    No: 1689,
                    Id: '18',
                    TestName: 'Get all scheduler APIs and check above scheduler version active',
                    Url: '/sites/schedulers/$admin_path/schedulers-list-arr',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((res) => {
                          if (res.name === 'sch_1') {
                            res.codeVersions.forEach((ve)=>{
                              if (ve.isActive === true) expect(ve.version).eql("1.0.0");
                            });
                          }
                        });
                    `,
                    // @formatter:on
                },
                {
                    TestName: '19,20,21,22,23,24,25,26 for ticket 216',
                },
                {
                    No: 1690,
                    Id: '19',
                    TestName: 'Create Utility Class',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1036']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Utilitycheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['UtilityClassId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1691,
                    Id: '20',
                    TestName: 'Update Above Utility Class',
                    Url: '/sites/utility-classes/$utilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1037']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$utilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['UtilityClassId']);`,
                    // @formatter:on
                },
                {
                    No: 1692,
                    Id: '21',
                    TestName: 'Add new version in Above Utility Class',
                    Url: '/sites/utility-classes/$utilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1038']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$utilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['UtilityClassId']);`,
                    // @formatter:on
                },
                {
                    No: 1693,
                    Id: '22',
                    TestName: 'Make Above version active',
                    Url: '/sites/utility-classes/$utilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1039']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$utilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['UtilityClassId']);`,
                    // @formatter:on
                },
                {
                    No: 1694,
                    Id: '23',
                    TestName: 'Get Above Utility Class',
                    Url: '/sites/utility-classes/$utilityClassId',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$utilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Utilitycheck");`,
                    // @formatter:on
                },
                {
                    No: 1695,
                    Id: '24',
                    TestName: 'Create Custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1040']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("UtilClassInCustAPI");`,
                    // @formatter:on
                },
                {
                    No: 1696,
                    Id: '25',
                    TestName: 'Use Above Custom API',
                    Url: '/custom-api/$admin_path/UtilClassInCustAPIPath',
                    Method: 'POST',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.ans).eql(25);`,
                    // @formatter:on
                },
                {
                    No: 1697,
                    Id: '26',
                    TestName: 'Delete Above Utility Class',
                    Url: '/sites/utility-classes/$utilityClassId',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$utilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Utilitycheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['UtilityClassId'];`,
                    // @formatter:on
                },
                {
                    TestName: '27 for ticket 655',
                },
                {
                    No: 1698,
                    Id: '27',
                    TestName: 'Create utility class without given the path',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7010']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide folderPath.");`,
                    // @formatter:on
                },
                {
                    TestName: 'If the utility name and the class name are different yet we can import and use it',
                },
                {
                    No: 1699,
                    Id: '28',
                    TestName: 'Create utility with the different class name',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7031']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('UtilityNameAndClassNameAreDifferent');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['utility-28'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1700,
                    Id: '29',
                    TestName: 'Create custom API in which the above utility class is imported and used',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('differentClassNameAndUtilityName');`,
                    // @formatter:on
                },
                {
                    No: 1701,
                    Id: '30',
                    TestName: 'Use Above Custom API',
                    Url: '/custom-api/$admin_path/differentClassNameAndUtilityName',
                    Method: 'POST',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(4);`,
                    // @formatter:on
                },
                {
                    TestName: '31 for ticket 690',
                },
                {
                    No: 1702,
                    Id: '31',
                    TestName: 'Try to update the above 28 number test cases utility class without the \'path\'',
                    Url: '/sites/utility-classes/$id',
                    Method: 'put',
                    Body: {
                        name: 'UtilityNameAndClassNameAreDifferent',
                        folderPath: '',
                        _id: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id',this.temp['utility-28']);
                        body._id = this.temp['utility-28'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].message).eql('Please provide folderPath.');
                        expect(resp.errors[0].code).eql(400);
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
                    No: 1703,
                    Id: '1',
                    TestName: 'Create Utility Class',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1007']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("OneeUtility");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['UtilityClassId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1704,
                    Id: '3',
                    TestName: 'Update Utility Class',
                    Url: '/sites/utility-classes/$UtilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1008']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$UtilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['UtilityClassId']);`,
                    // @formatter:on
                },
                {
                    No: 1705,
                    Id: '4',
                    TestName: 'Please provide Utility Class name',
                    Url: '/sites/utility-classes/$UtilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1010']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$UtilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide utility class name.");`,
                    // @formatter:on
                },
                {
                    No: 1706,
                    Id: '5',
                    TestName: 'Please provide unique Utility Class name',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1007']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide unique utility class name.");`,
                    // @formatter:on
                },
                {
                    No: 1707,
                    Id: '6',
                    TestName: 'Method not allow',
                    Url: '/sites/utility-classes',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1007']();`,
                    // @formatter:on
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Method not allowed.");`,
                    // @formatter:on
                },
                {
                    TestName: '7,8,9,10 for ticket 216',
                },
                {
                    No: 1708,
                    Id: '7',
                    TestName: 'Please provide unique Utility Class version name',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3011']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Duplicate version found with same name.');`,
                    // @formatter:on
                },
                {
                    No: 1709,
                    Id: '8',
                    TestName: 'Please provide unique Utility Class version name',
                    Url: '/sites/utility-classes/$UtilityClassId?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3012']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$UtilityClassId', this.temp['UtilityClassId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Duplicate version found with same name.');`,
                    // @formatter:on
                },
                {
                    No: 1710,
                    Id: '9',
                    TestName: 'Given space in Utility class name',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3013']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.name = "Unique Version";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Please provide valid class name.');`,
                    // @formatter:on
                },
                {
                    No: 1711,
                    Id: '11',
                    TestName: 'Save utility class with return NULL, UNDEFINED, NaN value',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3024']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("NullUndefinedNaN");`,
                    // @formatter:on
                },
                {
                    No: 1712,
                    Id: '12',
                    TestName: 'Import above Utility calss in this custom API. The Undefined Key:value pair removed by JSON',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body3').default['3025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("useNullUndefinedNaNFromUtilityClass");`,
                    // @formatter:on
                },
                {
                    No: 1713,
                    Id: '13',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/useNullUndefinedNaNFromUtilityClass',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getString).eql("This is response from getString");
                        expect(resp.data.getNull).eql(null);
                        expect(resp.data.getNan).eql(null);
                        expect(resp.data).to.not.have.key('getUndefined');
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'for ticket 319',
                },
            ],
        },
    ],
};

export default data;
