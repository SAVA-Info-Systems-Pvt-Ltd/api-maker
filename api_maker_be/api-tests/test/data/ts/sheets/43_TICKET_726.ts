import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'TICKET 726',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'INSTANCE_API',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 3687,
                    Id: '1',
                    TestName: 'Create events with mongodb > inventory > customers > Get_All',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstance']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3688,
                    Id: '2',
                    TestName: 'Create groups with selection of mongodb > inventory > customers > Get_All',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3689,
                    Id: '3',
                    TestName: 'Add pre/post hook in mongodb > inventory > customers > Get_All',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['prePostHooks']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3690,
                    Id: '4',
                    TestName: 'Add API settings in mongodb > inventory > customers > Get_All',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['apiSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3691,
                    Id: '5',
                    TestName: 'Add Collection settings in mongodb > inventory > customers',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.apiId = "__COLLECTION_SETTINGS__";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3692,
                    Id: '6',
                    TestName: 'Add Database settings in mongodb > inventory',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['DatabaseSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3693,
                    Id: '7',
                    TestName: 'Add new Log profile with mongodb > inventory > customers > Get_All',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3694,
                    Id: '8',
                    TestName: 'Add new Web socket event with mongodb > inventory > customers > Get_All',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3695,
                    Id: '9',
                    TestName: 'Get the list of instance',
                    Url: '/sites/instances/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7067']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongodb-ins'] =_.find(resp.data, o=>o.name==='mongodb');`,
                    // @formatter:on
                },
                {
                    No: 3696,
                    Id: '10',
                    TestName: 'Now change the instance name of the instance \'mongodb\'',
                    Url: '/sites/instances/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['mongodb-ins'];
                        body.name = "mongodb11";
                        finalUrl=finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                },
                {
                    No: 3697,
                    Id: '11',
                    TestName: 'Get all events to check the updated the instance name in that',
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
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.name==='renameInstance')).triggerOnApis[0].instanceName).eql("mongodb11");`,
                    // @formatter:on
                },
                {
                    No: 3698,
                    Id: '12',
                    TestName: 'Try to create events with old instance name and it will give an error',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.name = 'notSave';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongodb].");`,
                    // @formatter:on
                },
                {
                    No: 3699,
                    Id: '13',
                    TestName: 'Create events with new instance name and it will success',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'saved';
                        body.triggerOnApis[0].instanceName = 'mongodb11';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("saved");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved-event']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3700,
                    Id: '14',
                    TestName: 'Delete \'renameInstance\' event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstance']._id;`,
                    // @formatter:on
                },
                {
                    No: 3701,
                    Id: '15',
                    TestName: 'Delete \'saved\' event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['saved-event']._id;`,
                    // @formatter:on
                },
                {
                    No: 3702,
                    Id: '16',
                    TestName: 'Get all the groups',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.instanceNames[0]).eql('mongodb11');
                        expect(resp.data.queryParams.databaseNames[0]).contains('mongodb11');
                        expect(resp.data.queryParams.collectionNames[0]).contains('mongodb11');
                        expect(resp.data.queryParams.supportedApiNames[0]).contains('mongodb11');
                        expect(resp.data.queryParams.fields[0]).contains('mongodb11');
                    `,
                    // @formatter:on
                },
                {
                    No: 3703,
                    Id: '17',
                    TestName: 'Create group with new instance name and it will success',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'saved';
                        body.queryParams.instanceNames = ['mongodb11'];
                        body.queryParams.databaseNames = ['mongodb11:inventory'];
                        body.queryParams.collectionNames = ['mongodb11:inventory:customers'];
                        body.queryParams.supportedApiNames = ['mongodb11:inventory:customers:SCHEMA_GET_ALL'];
                        body.queryParams.fields = ['mongodb11:inventory:customers:customer_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("saved");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['saved-group']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3704,
                    Id: '18',
                    TestName: 'Delete \'renameInstance\' group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3705,
                    Id: '19',
                    TestName: 'Delete \'saved\' group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['saved-group']._id;`,
                    // @formatter:on
                },
                {
                    No: 3706,
                    Id: '20',
                    TestName: 'Get hooks of the mongodb > inventory > customers > Get_All',
                    Url: '/sites/instances/test/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7068']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.id==='SCHEMA_GET_ALL')).instanceName).eql('mongodb11');`,
                    // @formatter:on
                },
                {
                    No: 3707,
                    Id: '21',
                    TestName: 'Try to add pre/post hook with old instance name and get an error',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongodb].");`,
                    // @formatter:on
                },
                {
                    No: 3708,
                    Id: '22',
                    TestName: 'Add pre/post hook with new instance name and we get the error message \'API hooks already exists\'',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongodb11';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("API Hooks already exists.");`,
                    // @formatter:on
                },
                {
                    No: 3709,
                    Id: '23',
                    TestName: 'Remove pre/post hooks added in testcase-3',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongodb11';
                        body.preHooks = [];
                        body.postHooks = [];
                        finalUrl=finalUrl+ this.temp['prePostHooks']._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3710,
                    Id: '24',
                    TestName: 'Get API setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongodb11';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql('mongodb11');`,
                    // @formatter:on
                },
                {
                    No: 3711,
                    Id: '25',
                    TestName: 'Try to add API settings with old instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to find instance with name [mongodb].');`,
                    // @formatter:on
                },
                {
                    No: 3712,
                    Id: '26',
                    TestName: 'Add API settings with new instanceName and get error \'API Settings already exists.\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongodb11';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('API Settings already exists.');`,
                    // @formatter:on
                },
                {
                    No: 3713,
                    Id: '27',
                    TestName: 'Delete the API setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['apiSetting']._id;`,
                    // @formatter:on
                },
                {
                    No: 3714,
                    Id: '28',
                    TestName: 'Get Collection setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongodb11';
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql('mongodb11');`,
                    // @formatter:on
                },
                {
                    No: 3715,
                    Id: '29',
                    TestName: 'Try to add Collection settings with old instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.apiId = "__COLLECTION_SETTINGS__";`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to find instance with name [mongodb].');`,
                    // @formatter:on
                },
                {
                    No: 3716,
                    Id: '30',
                    TestName: 'Add Collection settings with new instanceName and get error \'Collection Settings already exists.\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "__COLLECTION_SETTINGS__";
                        body.instanceName = 'mongodb11';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('API Settings already exists.');`,
                    // @formatter:on
                },
                {
                    No: 3717,
                    Id: '31',
                    TestName: 'Delete the Collection setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['collectionSetting']._id;`,
                    // @formatter:on
                },
                {
                    No: 3718,
                    Id: '32',
                    TestName: 'Get Database setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongodb11';
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql('mongodb11');`,
                    // @formatter:on
                },
                {
                    No: 3719,
                    Id: '33',
                    TestName: 'Try to add Database settings with old instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "__COLLECTION_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('Unable to find instance with name [mongodb].');`,
                    // @formatter:on
                },
                {
                    No: 3720,
                    Id: '34',
                    TestName: 'Add Database settings with new instanceName and get error \'Datbase Settings already exists.\'',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                        body.instanceName = 'mongodb11';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('API Settings already exists.');`,
                    // @formatter:on
                },
                {
                    No: 3721,
                    Id: '35',
                    TestName: 'Delete the Database setting',
                    Url: '/sites/instance-api-settings/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['DatabaseSetting']._id;`,
                    // @formatter:on
                },
                {
                    No: 3722,
                    Id: '36',
                    TestName: 'Get log profile',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.supportedApiLog).eql({'mongodb11:inventory:customers:SCHEMA_GET_ALL': { saveResponseInLog: true }});
                        expect(resp.data.queryParams.instanceNames[0]).eql('mongodb11');
                        expect(resp.data.queryParams.databaseNames[0]).eql('mongodb11:inventory');
                        expect(resp.data.queryParams.collectionNames[0]).eql('mongodb11:inventory:customers');
                        expect(resp.data.queryParams.supportedApiNames[0]).eql('mongodb11:inventory:customers:SCHEMA_GET_ALL');
                    `,
                    // @formatter:on
                },
                {
                    No: 3723,
                    Id: '37',
                    TestName: 'Add new Log profile with New instance name and it success',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'saved';
                        body.queryParams.instanceNames = ['mongodb11'];
                        body.queryParams.databaseNames = ['mongodb11:inventory'];
                        body.queryParams.collectionNames = ['mongodb11:inventory:customers'];
                        body.queryParams.supportedApiNames = ['mongodb11:inventory:customers:SCHEMA_GET_ALL'];
                        body.supportedApiLog = {'mongodb11:inventory:customers:SCHEMA_GET_ALL': {saveResponseInLog: true,},}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile37']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3724,
                    Id: '38',
                    TestName: 'Delete Log profile saved in test case 7',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    No: 3725,
                    Id: '39',
                    TestName: 'Delete Log profile saved in test case 37',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile37']._id;`,
                    // @formatter:on
                },
                {
                    No: 3726,
                    Id: '40',
                    TestName: 'Get web socket and check the instanceName',
                    Url: '/sites/web-socket-events/test/get-ws-event-kendo-grid',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data,o=>o.apiCategory==='INSTANCES')).instanceName).eql('mongodb11');`,
                    // @formatter:on
                },
                {
                    No: 3727,
                    Id: '41',
                    TestName: 'Add new Web socket event with',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7066']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongodb11';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql('You have already added this instance API.');`,
                    // @formatter:on
                },
                {
                    No: 3728,
                    Id: '42',
                    TestName: 'Delete web socket event which is added in test case 8',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3729,
                    Id: '43',
                    TestName: 'Now change the instance name to the instance \'mongodb\'',
                    Url: '/sites/instances/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['mongodb-ins'];
                        body.name = "mongodb";
                        finalUrl=finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Add instance name in Events, groups, hooks, API settings, log profile, schemas, web socket events and than after Delete instance and check the all that have instance name or not',
                },
                {
                    No: 3730,
                    Id: '44',
                    TestName: 'Add new intance',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8000']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('mongo_alias');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongoAlias']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3731,
                    Id: '45',
                    TestName: 'Create events with mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.triggerOnApis[0].instanceName='mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstance']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3732,
                    Id: '46',
                    TestName: 'Create groups with selection of mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3733,
                    Id: '47',
                    TestName: 'Add pre/post hook in mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName='mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['prePostHooks']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3734,
                    Id: '48',
                    TestName: 'Add API settings in mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName='mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongo_alias");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['apiSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3735,
                    Id: '49',
                    TestName: 'Add Collection settings in mongo_alias > inventory > customers',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.apiId = "__COLLECTION_SETTINGS__";
                        body.instanceName='mongo_alias';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongo_alias");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['collectionSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3736,
                    Id: '50',
                    TestName: 'Add Database settings in mongo_alias > inventory',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName='mongo_alias';
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongo_alias");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['DatabaseSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3737,
                    Id: '51',
                    TestName: 'Add new Log profile with mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3738,
                    Id: '52',
                    TestName: 'Add new Web socket event with mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName='mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongo_alias");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3739,
                    Id: '53',
                    TestName: 'Now delete the above instance',
                    Url: '/sites/instances/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['mongoAlias']._id;`,
                    // @formatter:on
                },
                {
                    No: 3740,
                    Id: '54',
                    TestName: 'Get all events to check the removed the instance name in that',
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
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].triggerOnApis).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3741,
                    Id: '55',
                    TestName: 'Delete \'renameInstance\' event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstance']._id;`,
                    // @formatter:on
                },
                {
                    No: 3742,
                    Id: '56',
                    TestName: 'Try to create events with deleted instance name and it will give an error',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.triggerOnApis[0].instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3743,
                    Id: '57',
                    TestName: 'Get all the groups',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.instanceNames).eql([]);
                        expect(resp.data.queryParams.databaseNames).eql([]);
                        expect(resp.data.queryParams.collectionNames).eql([]);
                        expect(resp.data.queryParams.supportedApiNames).eql([]);
                        expect(resp.data.queryParams.fields).eql([]);
                    `,
                    // @formatter:on
                },
                {
                    No: 3744,
                    Id: '58',
                    TestName: 'Create group with deleted instance name and it will get error',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'saved';
                        body.queryParams.instanceNames = ['mongo_alias'];
                        body.queryParams.databaseNames = ['mongo_alias:inventory'];
                        body.queryParams.collectionNames = ['mongo_alias:inventory:customers'];
                        body.queryParams.supportedApiNames = ['mongo_alias:inventory:customers:SCHEMA_GET_ALL'];
                        body.queryParams.fields = ['mongo_alias:inventory:customers:customer_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3745,
                    Id: '59',
                    TestName: 'Delete \'renameInstance\' group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3746,
                    Id: '60',
                    TestName: 'Get hooks of the mongo_alias > inventory > customers > Get_All',
                    Url: '/sites/instances/test/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7068']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0]._id = 'mongo_alias:inventory:customers'
                        body[0].instanceName = 'mongo_alias';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3747,
                    Id: '61',
                    TestName: 'Try to add pre/post hook with old instance name and get an error',
                    Url: '/sites/instance-api-hooks',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3748,
                    Id: '61A',
                    TestName: 'The hooks added for the alias went away with the alias : there is nothing left to empty',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find record with id");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongodb';
                        body.preHooks = [];
                        body.postHooks = [];
                        finalUrl=finalUrl+ this.temp['prePostHooks']._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3749,
                    Id: '62',
                    TestName: 'Get API setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 3750,
                    Id: '63',
                    TestName: 'Try to add API settings with deleted instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3751,
                    Id: '64',
                    TestName: 'Get Collection setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongo_alias';
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 3752,
                    Id: '65',
                    TestName: 'Try to add Collection settings with deleted instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongo_alias';
                        body.apiId = "__COLLECTION_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3753,
                    Id: '66',
                    TestName: 'Get Database setting and check the instanceName',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongo_alias';
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 3754,
                    Id: '67',
                    TestName: 'Try to add Database settings with deleted instanceName and get an error',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.instanceName = 'mongo_alias';
                        body.apiId = "__DATABASE_SETTINGS__";
                        body.collectionName = "__DATABASE_SETTINGS__";
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3755,
                    Id: '68',
                    TestName: 'Get log profile',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.supportedApiLog).to.not.have.key('mongo_alias:inventory:customers:SCHEMA_GET_ALL');
                        expect(resp.data.queryParams.instanceNames).to.not.include('mongo_alias');
                        expect(resp.data.queryParams.databaseNames).to.not.include('mongo_alias:inventory');
                        expect(resp.data.queryParams.collectionNames).to.not.include('mongo_alias:inventory:customers');
                        expect(resp.data.queryParams.supportedApiNames).to.not.include('mongo_alias:inventory:customers:SCHEMA_GET_ALL');
                    `,
                    // @formatter:on
                },
                {
                    No: 3756,
                    Id: '69',
                    TestName: 'Add new Log profile with Deleted instance name and it get error',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7065']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'notSaved';
                        body.queryParams.instanceNames = ['mongo_alias'];
                        body.queryParams.databaseNames = ['mongo_alias:inventory'];
                        body.queryParams.collectionNames = ['mongmongo_aliasodb11:inventory:customers'];
                        body.queryParams.supportedApiNames = ['mongo_alias:inventory:customers:SCHEMA_GET_ALL'];
                        body.supportedApiLog = {'mongo_alias:inventory:customers:SCHEMA_GET_ALL': {saveResponseInLog: true,},}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3757,
                    Id: '70',
                    TestName: 'Get web socket and check the instanceName',
                    Url: '/sites/web-socket-events/test/get-ws-event-kendo-grid',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3758,
                    Id: '71',
                    TestName: 'Add new Web socket event with',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7066']();`,
                    // @formatter:on
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Unable to find instance with name [mongo_alias].");`,
                    // @formatter:on
                },
                {
                    No: 3759,
                    Id: '72',
                    TestName: 'Delete Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile']._id;`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'CUSTOM_API',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 3760,
                    Id: '1',
                    TestName: 'Create custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ticket726");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ca-323'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3761,
                    Id: '2',
                    TestName: 'Create events with add above custom API',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("CCAI");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ev-2'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3762,
                    Id: '3',
                    TestName: 'Create groups with selection of above custom API',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7082']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3763,
                    Id: '4',
                    TestName: 'Add new Log profile with addded above custom API',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3764,
                    Id: '5',
                    TestName: 'Add new Web socket event with added above custom API',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customApiName).eql("ticket726");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3765,
                    Id: '6',
                    TestName: 'Update the name of the above added custom API',
                    Url: '/sites/functions/$id/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo=body.functionBasicInfo.replace('ticket726','ticket');
                        finalUrl=finalUrl.replace('$id',this.temp['ca-323']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 3766,
                    Id: '7',
                    TestName: 'Get above created event and check the custom API name in that is changed or not',
                    Url: '/sites/am-events/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ev-2'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.triggerOnApis[0].customApiName).eql('ticket');`,
                    // @formatter:on
                },
                {
                    No: 3767,
                    Id: '8',
                    TestName: 'Get above created group and check the custom API name in that is changed or not',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.customApiNames[0]).eql("ticket");`,
                    // @formatter:on
                },
                {
                    No: 3768,
                    Id: '9',
                    TestName: 'Get above created Log profile and check the custom API name in that is changed or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.customApiNames[0]).eql("ticket");
                        expect(resp.data.functionsLog).eql({ticket:{saveResponseInLog:true }});
                    `,
                    // @formatter:on
                },
                {
                    No: 3769,
                    Id: '10',
                    TestName: 'Get web socket and check the Custom API name',
                    Url: '/sites/web-socket-events/test/get-ws-event-kendo-grid',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data,o=>o.apiCategory==="CUSTOM_APIS")).customApiName).eql("ticket");`,
                    // @formatter:on
                },
                {
                    No: 3770,
                    Id: '11',
                    TestName: 'Delete above added custom API',
                    Url: '/sites/functions/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ca-323'];`,
                    // @formatter:on
                },
                {
                    No: 3771,
                    Id: '12',
                    TestName: 'Delete above added Event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ev-2'];`,
                    // @formatter:on
                },
                {
                    No: 3772,
                    Id: '13',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3773,
                    Id: '14',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    No: 3774,
                    Id: '15',
                    TestName: 'The WS event went away with the custom API it called : there is nothing left to delete',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Record not found in the database");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Add Custom API in Events, Test cases, groups, log profile, web socket events and than after Delete custom API and check the all that have Custom API or not',
                },
                {
                    No: 3775,
                    Id: '16',
                    TestName: 'Create custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ticket726");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ca-323'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3776,
                    Id: '17',
                    TestName: 'Create events with add above custom API',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("CCAI");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ev-2'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3777,
                    Id: '18',
                    TestName: 'Create groups with selection of above custom API',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7082']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3778,
                    Id: '19',
                    TestName: 'Add new Log profile with addded above custom API',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3779,
                    Id: '20',
                    TestName: 'Add new Web socket event with added above custom API',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.customApiName).eql("ticket726");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3780,
                    Id: '21',
                    TestName: 'Now Delete above added custom API',
                    Url: '/sites/functions/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ca-323'];`,
                    // @formatter:on
                },
                {
                    No: 3781,
                    Id: '22',
                    TestName: 'Get above created event and check the custom API name',
                    Url: '/sites/am-events/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ev-2'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.triggerOnApis).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3782,
                    Id: '23',
                    TestName: 'Get above created group and check the custom API name',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.customApiNames).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3783,
                    Id: '24',
                    TestName: 'Get above created Log profile and check the custom API name',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.customApiNames).eql([]);
                        expect(resp.data.functionsLog).eql({});
                    `,
                    // @formatter:on
                },
                {
                    No: 3784,
                    Id: '25',
                    TestName: 'Get web socket and check the custom API name',
                    Url: '/sites/web-socket-events/test/get-ws-event-kendo-grid',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3785,
                    Id: '26',
                    TestName: 'Delete above added Event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ev-2'];`,
                    // @formatter:on
                },
                {
                    No: 3786,
                    Id: '27',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3787,
                    Id: '28',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    No: 3788,
                    Id: '29',
                    TestName: 'The WS event went away with the custom API it called : there is nothing left to delete',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Record not found in the database");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'Events => Log Profile',
                },
                {
                    No: 3789,
                    Id: '1',
                    TestName: 'Create events with name \'renameInstance\'',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstance']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3790,
                    Id: '2',
                    TestName: 'Add new Log profile with addded above Event',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3791,
                    Id: '3',
                    TestName: 'Change the name of the above added event',
                    Url: '/sites/am-events/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl=finalUrl+this.temp['renameInstance']._id;
                        body._id  = this.temp['renameInstance']._id;
                        body.name = 'ChangeName';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ChangeName");`,
                    // @formatter:on
                },
                {
                    No: 3792,
                    Id: '4',
                    TestName: 'Get above created Log profile and check the Event API name in that is changed or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.eventNames[0]).eql("ChangeName");`,
                    // @formatter:on
                },
                {
                    No: 3793,
                    Id: '5',
                    TestName: 'Delete above added Event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstance']._id;`,
                    // @formatter:on
                },
                {
                    No: 3794,
                    Id: '6',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'WS events => Groups, Log profiles',
                },
                {
                    No: 3795,
                    Id: '7',
                    TestName: 'Add new Web socket event, we will change its name later and check in Groups and LogProfiles',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ws_name");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3796,
                    Id: '8',
                    TestName: 'Create group with selection of above WS event',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7085']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3797,
                    Id: '9',
                    TestName: 'Add new Log profile with addded above WS Event',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3798,
                    Id: '10',
                    TestName: 'Now change the name of the web socket added custom API',
                    Url: '/sites/web-socket-events/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'sleepTime';
                        finalUrl=finalUrl+this.temp['webSocketEvent']._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("sleepTime");`,
                    // @formatter:on
                },
                {
                    No: 3799,
                    Id: '11',
                    TestName: 'Get above created Log profile and check the WS Event API name in that is changed or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.webSocketEventNames[0]).eql("WebSocket Events:sleepTime");
                        expect(resp.data.webSocketEventsLog).eql({ 'WebSocket Events:sleepTime': { saveResponseInLog: true } });;
                    `,
                    // @formatter:on
                },
                {
                    No: 3800,
                    Id: '12',
                    TestName: 'Get above created group and check the WS event name in that is changed or not',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.webSocketEventNames[0]).eql("WebSocket Events:sleepTime");`,
                    // @formatter:on
                },
                {
                    No: 3801,
                    Id: '13',
                    TestName: 'Delete above added WS event',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3802,
                    Id: '14',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3803,
                    Id: '15',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Utility class => Test cases',
                },
                {
                    No: 3804,
                    Id: '16',
                    TestName: 'Add new utility class',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameUC");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameUC']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3805,
                    Id: '17',
                    TestName: 'Add new \'AM test case\' with above utility class',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7074']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("firstTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['firstTest']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3806,
                    Id: '18',
                    TestName: 'Now update the above added utility class name',
                    Url: '/sites/utility-classes/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'changeNameUC';
                        body._id = this.temp['renameUC']._id;
                        finalUrl=finalUrl+this.temp['renameUC']._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("changeNameUC");`,
                    // @formatter:on
                },
                {
                    No: 3807,
                    Id: '19',
                    TestName: 'Get above added test cases and check the name of the utiltiy class',
                    Url: '/sites/am-test-cases/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['firstTest']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.utilityClassName).eql("changeNameUC");`,
                    // @formatter:on
                },
                {
                    No: 3808,
                    Id: '20',
                    TestName: 'Delete above utility class',
                    Url: '/sites/utility-classes/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameUC']._id;`,
                    // @formatter:on
                },
                {
                    No: 3809,
                    Id: '21',
                    TestName: 'The test case went away with the custom API it tests : there is nothing left to delete',
                    Url: '/sites/am-test-cases/',
                    Method: 'delete',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Record not found in the database");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['firstTest']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Groups => Api users',
                },
                {
                    No: 3810,
                    Id: '22',
                    TestName: 'Create group',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3811,
                    Id: '23',
                    TestName: 'Add new API user',
                    Url: '/sites/api-users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7075']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['apiUser']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3812,
                    Id: '24',
                    TestName: 'Update above API user and select above group',
                    Url: '/sites/api-users/',
                    Method: 'put',
                    Body: {
                        _id: '',
                        name: 'Mahesh',
                        username: 'mahesh',
                        groupNames: [],
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['apiUser']._id;
                        body.user = ST.g.adminUser._id;
                        body.groupNames=['renameInstance'];
                        finalUrl=finalUrl+this.temp['apiUser']._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3813,
                    Id: '25',
                    TestName: 'Update the name of the above added group',
                    Url: '/sites/groups/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'updatedGroup';
                        body._id = this.temp['renameInstanceGroup']._id;
                        finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3814,
                    Id: '26',
                    TestName: 'Get the above API user and check the group name is changed or not',
                    Url: '/sites/api-users/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['apiUser']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.groupNames[0]).eql('updatedGroup');`,
                    // @formatter:on
                },
                {
                    No: 3815,
                    Id: '27',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3816,
                    Id: '28',
                    TestName: 'Delete above added API User',
                    Url: '/sites/api-users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['apiUser']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Schedulers => Log profiles',
                },
                {
                    No: 3817,
                    Id: '29',
                    TestName: 'Add new scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7076']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schedulerFirst']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3818,
                    Id: '30',
                    TestName: 'Add new Log profile with above addded Scheduler',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3819,
                    Id: '31',
                    TestName: 'Update the name of the scheduler',
                    Url: '/sites/schedulers/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7076']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.name = 'scheduler1';
                        body._id = this.temp['schedulerFirst']._id;
                        finalUrl=finalUrl+this.temp['schedulerFirst']._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('scheduler1');`,
                    // @formatter:on
                },
                {
                    No: 3820,
                    Id: '32',
                    TestName: 'Get above created Log profile and check the scheduler name is changed or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.schedulerNames[0]).eql("scheduler1");`,
                    // @formatter:on
                },
                {
                    No: 3821,
                    Id: '33',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    No: 3822,
                    Id: '34',
                    TestName: 'Delete above added Scheduler',
                    Url: '/sites/schedulers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['schedulerFirst']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'WS events => Log profiles -> Saved Logs, instance, custom APIs',
                },
                {
                    No: 3823,
                    Id: '35',
                    TestName: 'Add new Web socket event, add instance details',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7089']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiCategory).eql("INSTANCES");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['InsWebSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3824,
                    Id: '36',
                    TestName: 'Add new Web socket event, add Custom Api details',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7090']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiCategory).eql("CUSTOM_APIS");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['CusWebSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3825,
                    Id: '38',
                    TestName: 'Add new Log profile with addded above all WS Events',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7091']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3826,
                    Id: '39',
                    TestName: 'Get the list of instance',
                    Url: '/sites/instances/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7067']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongodb-ins'] =_.find(resp.data, o=>o.name==='mongodb');`,
                    // @formatter:on
                },
                {
                    No: 3827,
                    Id: '40',
                    TestName: 'Now change the instance name of the instance \'mongodb\'',
                    Url: '/sites/instances/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['mongodb-ins'];
                        body.name = "mongodb11";
                        finalUrl=finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                },
                {
                    No: 3828,
                    Id: '41',
                    TestName: 'Update the name of the \'sleepTime\' custom API',
                    Url: '/sites/functions/$id/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo=body.functionBasicInfo.replace('ticket726','ticket');
                        finalUrl=finalUrl.replace('$id',ST.g.sleepTimeCustomApi._id);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).eql(1);`,
                    // @formatter:on
                },
                {
                    No: 3829,
                    Id: '44',
                    TestName: 'Get above created Log profile and check the custom API, Ins API name that is changed or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.webSocketEventsLog).eql({
                          'Instance APIs:mongodb11:inventory:customers:Get all - schema': { saveResponseInLog: true },
                          'Custom APIs:ticket': { saveResponseInLog: true },
                        });
                        expect(resp.data.queryParams.webSocketEventNames).eql([
                          'Instance APIs:mongodb11:inventory:customers:Get all - schema',
                          'Custom APIs:ticket'
                        ]);;
                    `,
                    // @formatter:on
                },
                {
                    No: 3830,
                    Id: '45',
                    TestName: 'Delete above added WS event',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['InsWebSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3831,
                    Id: '46',
                    TestName: 'Delete above added WS event',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['CusWebSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3832,
                    Id: '48',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    No: 3833,
                    Id: '49',
                    TestName: 'Now change the instance name to the instance \'mongodb\'',
                    Url: '/sites/instances/$id',
                    Method: 'put',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body = this.temp['mongodb-ins'];
                        body.name = "mongodb";
                        finalUrl=finalUrl.replace('$id', body._id);
                    `,
                    // @formatter:on
                },
                {
                    No: 3834,
                    Id: '50',
                    TestName: 'Update the name of the \'sleepTime\' custom API',
                    Url: '/sites/functions/$id/replace',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionBasicInfo=body.functionBasicInfo.replace('ticket726','sleepTime');
                        body.functionBasicInfo=body.functionBasicInfo.replace('ticket726','sleepTime');
                        body.functionBasicInfo=body.functionBasicInfo.replace('/ticket726','/sleepTime');
                        finalUrl=finalUrl.replace('$id',ST.g.sleepTimeCustomApi._id);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.modifiedCount).eql(1);`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete Events => Log Profile',
                },
                {
                    No: 3835,
                    Id: '52',
                    TestName: 'Create events with name \'renameInstance\'',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstance']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3836,
                    Id: '53',
                    TestName: 'Add new Log profile with addded above Event',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7083']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3837,
                    Id: '54',
                    TestName: 'Delete above added Event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstance']._id;`,
                    // @formatter:on
                },
                {
                    No: 3838,
                    Id: '55',
                    TestName: 'Get above created Log profile and check the Event API name in that',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.eventNames).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3839,
                    Id: '56',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete WS events => Groups, Log profiles',
                },
                {
                    No: 3840,
                    Id: '57',
                    TestName: 'Add new Web socket event, check in Groups and LogProfiles',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ws_name");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3841,
                    Id: '58',
                    TestName: 'Create group with selection of above WS event',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7085']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3842,
                    Id: '59',
                    TestName: 'Add new Log profile with addded above WS Event',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7084']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3843,
                    Id: '60',
                    TestName: 'Delete above added WS event',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3844,
                    Id: '61',
                    TestName: 'Get above created Log profile and check the WS Event',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.webSocketEventNames).eql([]);
                        expect(resp.data.webSocketEventsLog).eql({});
                    `,
                    // @formatter:on
                },
                {
                    No: 3845,
                    Id: '62',
                    TestName: 'Get above created group and check the WS event name in that',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.webSocketEventNames).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3846,
                    Id: '63',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3847,
                    Id: '64',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete Utility class => Test cases',
                },
                {
                    No: 3848,
                    Id: '65',
                    TestName: 'Add new utility class',
                    Url: '/sites/utility-classes',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameUC");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameUC']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3849,
                    Id: '66',
                    TestName: 'Add new \'AM test case\' with above utility class',
                    Url: '/sites/am-test-cases',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7074']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("firstTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['firstTest']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3850,
                    Id: '67',
                    TestName: 'Delete above utility class',
                    Url: '/sites/utility-classes/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameUC']._id;`,
                    // @formatter:on
                },
                {
                    No: 3851,
                    Id: '68',
                    TestName: 'Get all test cases and check the name of the utiltiy class',
                    Url: '/sites/am-test-cases/query',
                    Body: {
                        find: {
                            user: '',
                            active: true,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data,o=>o.name==="firstTest")).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 3852,
                    Id: '69',
                    TestName: 'The test case went away with the custom API it tests : there is nothing left to delete',
                    Url: '/sites/am-test-cases/',
                    Method: 'delete',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Record not found in the database");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['firstTest']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete Groups => Api users',
                },
                {
                    No: 3853,
                    Id: '70',
                    TestName: 'Create group',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3854,
                    Id: '71',
                    TestName: 'Add new API user',
                    Url: '/sites/api-users',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7075']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['apiUser']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3855,
                    Id: '72',
                    TestName: 'Update above API user and select above group',
                    Url: '/sites/api-users/',
                    Method: 'put',
                    Body: {
                        _id: '',
                        name: 'Mahesh',
                        username: 'mahesh',
                        groupNames: [],
                        user: '',
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['apiUser']._id;
                        body.user = ST.g.adminUser._id;
                        body.groupNames=['renameInstance'];
                        finalUrl=finalUrl+this.temp['apiUser']._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 3856,
                    Id: '73',
                    TestName: 'Delete above added Group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3857,
                    Id: '74',
                    TestName: 'Get the above API user and check the group name',
                    Url: '/sites/api-users/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['apiUser']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.groupNames).to.not.includes('renameInstance');`,
                    // @formatter:on
                },
                {
                    No: 3858,
                    Id: '75',
                    TestName: 'Delete above added API User',
                    Url: '/sites/api-users/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['apiUser']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete Schedulers => Log profiles',
                },
                {
                    No: 3859,
                    Id: '76',
                    TestName: 'Add new scheduler',
                    Url: '/sites/schedulers',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7076']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schedulerFirst']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3860,
                    Id: '77',
                    TestName: 'Add new Log profile with above addded Scheduler',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3861,
                    Id: '78',
                    TestName: 'Delete above added Scheduler',
                    Url: '/sites/schedulers/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['schedulerFirst']._id;`,
                    // @formatter:on
                },
                {
                    No: 3862,
                    Id: '79',
                    TestName: 'Get above created Log profile and check the scheduler name is there or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.schedulerNames).to.not.includes("schedulerFirst");`,
                    // @formatter:on
                },
                {
                    No: 3863,
                    Id: '80',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'Delete WS events => Log profiles -> Saved Logs, instance, custom APIs',
                },
                {
                    No: 3864,
                    Id: '81',
                    TestName: 'Add new intance',
                    Url: '/sites/instances',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8000']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('mongo_alias');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['mongoAlias']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3865,
                    Id: '82',
                    TestName: 'Add new Web socket event, add instance details',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7089']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = 'mongo_alias';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiCategory).eql("INSTANCES");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['InsWebSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3866,
                    Id: '83',
                    TestName: 'Create custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("ticket726");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ca-323'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3867,
                    Id: '84',
                    TestName: 'Add new Web socket event, add Custom Api details',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7090']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.customApiName = 'ticket726';`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.apiCategory).eql("CUSTOM_APIS");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['CusWebSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3868,
                    Id: '86',
                    TestName: 'Add new Log profile with addded above all WS Events',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8003']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3869,
                    Id: '87',
                    TestName: 'Now delete the above instance',
                    Url: '/sites/instances/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['mongoAlias']._id;`,
                    // @formatter:on
                },
                {
                    No: 3870,
                    Id: '88',
                    TestName: 'Now Delete above added custom API',
                    Url: '/sites/functions/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['ca-323'];`,
                    // @formatter:on
                },
                {
                    No: 3871,
                    Id: '90',
                    TestName: 'Get above created Log profile and check the custom API, Ins API that is available or not',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.webSocketEventsLog).eql({});;
                        expect(resp.data.queryParams.webSocketEventNames).eql([]);;
                    `,
                    // @formatter:on
                },
                {
                    No: 3872,
                    Id: '91',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
                {
                    TestName: 'When schema is deleted it should delete The added instance API of that collection is removed from WS event',
                },
                {
                    No: 3873,
                    Id: '93',
                    TestName: 'Get schema of the customers table',
                    Url: '/sites/schemas/query',
                    Body: {
                        find: {
                            instanceName: 'mongodb',
                            databaseName: {
                                $regex: '^(inventory)$',
                                $options: 'i',
                            },
                            collectionName: 'customers',
                            active: true,
                            user: '',
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user=ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['schema'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 3874,
                    Id: '94',
                    TestName: 'Add new Web socket event with mongodb > inventory > customers > Get_All',
                    Url: '/sites/web-socket-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7066']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['webSocketEvent']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3875,
                    Id: '95',
                    TestName: 'Add API settings in mongodb > inventory > customers > Get_All',
                    Url: '/sites/instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.instanceName).eql("mongodb");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['apiSetting']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3876,
                    Id: '96',
                    TestName: 'Set the pre/post hooks of mongodb > inventory > customers > Get_All : its record is the one which is there',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7063']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        const find = { instanceName: 'mongodb', databaseName: 'inventory', collectionName: 'customers', apiId: 'SCHEMA_GET_ALL', user: ST.g.adminUser._id };
                        const found = await this.commonSitesApiServiceCall('POST', this.getUrlFromUrlProperty('/sites/instance-api-hooks/query'), undefined, undefined, undefined, { find }, undefined, undefined, false, true);
                        finalUrl = finalUrl + found[0]._id;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['prePostHooks']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3877,
                    Id: '97',
                    TestName: 'Create events with mongodb > inventory > customers > Get_All',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7061']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstance']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3878,
                    Id: '98',
                    TestName: 'Create groups with selection of mongodb > inventory > customers > Get_All',
                    Url: '/sites/groups',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7062']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("renameInstance");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['renameInstanceGroup']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3879,
                    Id: '99',
                    TestName: 'Add new Log profile with mongodb > inventory > customers > Get_All',
                    Url: '/sites/log-profile',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7065']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logProfile']=resp.data;`,
                    // @formatter:on
                },
                {
                    No: 3880,
                    Id: '100',
                    TestName: 'Now remove schema of the mongodb > inventory > customers > Get_All',
                    Url: '/sites/schemas/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['schema']._id;`,
                    // @formatter:on
                },
                {
                    No: 3881,
                    Id: '101',
                    TestName: 'Get web socket and check the deleted schema API is available or not',
                    Url: '/sites/web-socket-events/test/get-ws-event-kendo-grid',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3882,
                    Id: '102',
                    TestName: 'Get API setting and check the setting is available or not',
                    Url: '/sites/instance-api-settings/test/get-instance-api-settings',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7064']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql({});`,
                    // @formatter:on
                },
                {
                    No: 3883,
                    Id: '103',
                    TestName: 'Get hooks of the mongodb > inventory > customers > Get_All',
                    Url: '/sites/instances/test/instance-api-list',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body7').default['7068']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body[0].instanceName = 'mongodb';
                        body[0]._id = 'mongodb:inventory:customers';
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(_.find(resp.data, o=>o.id==='SCHEMA_GET_ALL')).eql(undefined);`,
                    // @formatter:on
                },
                {
                    No: 3884,
                    Id: '104',
                    TestName: 'Get all events to check the removed the instance name in that',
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
                    PreHook: `body.find.user = ST.g.adminUser._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].triggerOnApis).eql([]);`,
                    // @formatter:on
                },
                {
                    No: 3885,
                    Id: '105',
                    TestName: 'Get all the groups',
                    Url: '/sites/groups/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.queryParams.supportedApiNames).eql([]);
                        expect(resp.data.queryParams.fields).eql([]);
                    `,
                    // @formatter:on
                },
                {
                    No: 3886,
                    Id: '106',
                    TestName: 'Get log profile',
                    Url: '/sites/log-profile/',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['logProfile']._id;`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.supportedApiLog).eql({});
                        expect(resp.data.queryParams.supportedApiNames).eql([]);
                    `,
                    // @formatter:on
                },
                {
                    No: 3887,
                    Id: '107',
                    TestName: 'The WS event went away with the schema of its table : there is nothing left to delete',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Record not found in the database");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['webSocketEvent']._id;`,
                    // @formatter:on
                },
                {
                    No: 3888,
                    Id: '108',
                    TestName: 'Delete above added Event',
                    Url: '/sites/am-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['renameInstance']._id;`,
                    // @formatter:on
                },
                {
                    No: 3889,
                    Id: '109',
                    TestName: 'Delete above added group',
                    Url: '/sites/groups/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['renameInstanceGroup']._id;`,
                    // @formatter:on
                },
                {
                    No: 3890,
                    Id: '110',
                    TestName: 'Delete above added Log profile',
                    Url: '/sites/log-profile/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl+this.temp['logProfile']._id;`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
