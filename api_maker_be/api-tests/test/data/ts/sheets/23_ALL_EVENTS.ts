import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'ALL EVENTS',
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
                    No: 6488,
                    Id: '0xxx',
                    TestName: 'Save Event',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'FnlEvent',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("FnlEvent");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['savedId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6489,
                    Id: '0xx',
                    TestName: 'Update above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    Body: {
                        name: 'NewEventSave1',
                        apiCodeStr: `
                            import * as T from 'types';

                            /**
                             * [req, res, sys] are global objects available.
                             */
                            async function main(done) {
                                // Place your API code here.
                                done({ hello: 'NES_L1' });
                            };
                            module.exports = main;
                        `,
                        id: 0,
                        _id: '623ac0d34e99901710e2b7e4',
                        isDbEvent: true,
                        active: true,
                        user: '',
                        eventListeners: [
                            {
                                name: 'NES_L1',
                                apiCodeStr: `
                                    import * as T from 'types';

                                    /**
                                     * [req, res, sys] are global objects available.
                                     */
                                    async function main(done) {
                                        // Place your API code here.
                                        done({ hello: 'NES_L1' });
                                    };
                                    module.exports = main;
                                `,
                                id: 0,
                            },
                        ],
                        createdAt: '2022-03-22T12:36:33.550Z',
                        updatedAt: '2022-03-22T12:36:33.550Z',
                        __v: 0,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['savedId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data._id).eql(this.temp['savedId']);
                        expect(resp.success).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 6490,
                    Id: '0x',
                    TestName: 'Delete Event',
                    Url: '/sites/am-events/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['savedId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['savedId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['savedId'];`,
                    // @formatter:on
                },
                {
                    No: 1714,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Save mysql Event',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'myEvent',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("myEvent");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['myEventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1715,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Get mysql Event',
                    Url: '/sites/am-events/$admin_path',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('myEvent');`,
                    // @formatter:on
                },
                {
                    No: 1716,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Update above mysql Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1000']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myEventId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1717,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Add Listener above mysql Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myEventId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1718,
                    Id: '5',
                    Doc: 'NA',
                    TestName: 'Create custom api for call Event',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1075']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customID'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1719,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'update above custom api',
                    Url: '/sites/functions/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1076']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['customID']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1720,
                    Id: '7',
                    Doc: 'NA',
                    TestName: 'Call Custom api',
                    Url: '/custom-api/$admin_path/customAPICallEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1721,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Add Listener above mariadb Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.user = ST.g.adminUser._id.toString();
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mariadb");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mariadb");
                    `,
                    // @formatter:on
                },
                {
                    No: 1722,
                    Id: '9',
                    Doc: 'NA',
                    TestName: 'Call Custom api',
                    Url: '/custom-api/$admin_path/customAPICallEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1725,
                    Id: '12',
                    Doc: 'NA',
                    TestName: 'Add Listener above Postfresql Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.user = ST.g.adminUser._id.toString();
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"postgresql");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"postgresql");
                    `,
                    // @formatter:on
                },
                {
                    No: 1726,
                    Id: '13',
                    Doc: 'NA',
                    TestName: 'Call Custom api',
                    Url: '/custom-api/$admin_path/customAPICallEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1727,
                    Id: '14',
                    Doc: 'NA',
                    TestName: 'Add Listener above Mongodb Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1001']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.user = ST.g.adminUser._id.toString();
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mongodb");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mongodb");
                    `,
                    // @formatter:on
                },
                {
                    No: 1728,
                    Id: '15',
                    Doc: 'NA',
                    TestName: 'Call Custom api',
                    Url: '/custom-api/$admin_path/customAPICallEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1731,
                    Id: '18',
                    Doc: 'NA',
                    TestName: 'Remove Listener above myEvent',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    Body: {
                        name: 'myEvent_Update',
                        active: true,
                        eventListeners: [],
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myEventId']);
                    `,
                    // @formatter:on
                },
                {
                    TestName: '31,32,33,34,35,36,37,38,39,40 test cases for ticket 250',
                },
                {
                    No: 1732,
                    Id: '31',
                    Doc: 'NA',
                    TestName: 'Add Listener to mysql Event, Added save method with token and another save method without token both should work',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1142']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                        body._id = this.temp['myEventId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['myEventId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1733,
                    Id: '32',
                    Doc: 'NA',
                    TestName: 'Create custom api to use above listener of mysql event',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1143']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('testEventEmit');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['testEventEmitId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1734,
                    Id: '34',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/testEventEmit',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'An event emitted from inside a custom API is triggered after that custom API finishes, and it is not part of what \'x-am-wait-background-tasks\' drains. So 36 retries until the listener has inserted its rows, instead of everyone sleeping and hoping.',
                },
                {
                    No: 1735,
                    Id: '35',
                    Doc: 'NA',
                    TestName: 'Hit sleepTime custom API',
                    Url: '/custom-api/$admin_path/sleepTime?sleep=1',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['sleepTimeId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1736,
                    Id: '36',
                    Doc: 'NA',
                    TestName: 'Get all customers',
                    Collection: 'customers',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    RetryTillMillis: 10000, // waits for the event listener of 34 to insert its rows. See the note above 35.
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[resp.data.length - 1].first_name).eql('Guru2');
                        expect(resp.data[resp.data.length - 2].first_name).eql('Guru');
                    `,
                    // @formatter:on
                },
                {
                    No: 1737,
                    Id: '37',
                    Doc: 'NA',
                    TestName: 'Delete above added customers',
                    Url: '/schema/$admin_path/mongodb/inventory/customers/query/delete',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1146']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.deletedRowsCount).gte(2);`,
                    // @formatter:on
                },
                {
                    No: 1738,
                    Id: '38',
                    Doc: 'NA',
                    TestName: 'Delete mysql Event',
                    Url: '/sites/am-events/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['myEventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['myEventId']);`,
                    // @formatter:on
                },
                {
                    No: 1739,
                    Id: '39',
                    Doc: 'NA',
                    TestName: 'Delete customAPICallEvent',
                    Url: '/sites/functions/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['customID']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['customID']);`,
                    // @formatter:on
                },
                {
                    No: 1740,
                    Id: '40',
                    Doc: 'NA',
                    TestName: 'Delete testEventEmit',
                    Url: '/sites/functions/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['testEventEmitId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['testEventEmitId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp['myEventId'];
                        delete this.temp['customID'];
                        delete this.temp['testEventEmitId'];
                        delete this.temp['sleepTimeId'];
                    `,
                    // @formatter:on
                },
                {
                    No: 1741,
                    Id: '41',
                    Doc: 'NA',
                    TestName: 'Create api User',
                    Url: '/sites/api-users',
                    Body: {
                        name: 'blankUser',
                        username: 'blankUser',
                        apiUserPasswordPath: 'common.apiUserPasswords.default',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("blankUser");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['eventAuthorizationCheckId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1742,
                    Id: '42',
                    Doc: 'NA',
                    TestName: 'Create Event',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventAuthorizationCheck',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("eventAuthorizationCheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['eventAuthorizationCheckId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1743,
                    Id: '43',
                    Doc: 'NA',
                    TestName: 'Update above Event',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1085']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', this.temp['eventAuthorizationCheckId']);
                        body.user = ST.g.adminUser._id.toString();
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['eventAuthorizationCheckId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1744,
                    Id: '44',
                    Doc: 'NA',
                    TestName: 'Listener Added',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['eventAuthorizationCheckId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['eventAuthorizationCheckId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1745,
                    Id: '45',
                    Doc: 'NA',
                    TestName: 'Create Custom api',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1087']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['callEventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1746,
                    Id: '46',
                    Doc: 'NA',
                    TestName: 'Update Custom api',
                    Url: '/sites/functions/$admin_path/replace?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1088']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['callEventId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1747,
                    Id: '48',
                    Doc: 'NA',
                    TestName: 'Listener Added',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1089']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['eventAuthorizationCheckId']);
                        body.apiCodeStr = body.apiCodeStr.replace('$instance',"mysql_8");
                        body.eventListeners[0].apiCodeStr = body.eventListeners[0].apiCodeStr.replace('$instance',"mysql_8");
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.data._id).eql(this.temp['eventAuthorizationCheckId']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1748,
                    Id: '49',
                    Doc: 'NA',
                    TestName: 'Call Custom api',
                    Url: '/custom-api/$admin_path/callEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: '50 to 62 for ticket 387',
                },
                {
                    TestName: 'Hit instance API and check event is triggered or not.',
                },
                {
                    No: 1749,
                    Id: '50',
                    Doc: 'NA',
                    TestName: 'Get all instances to use below',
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
                    PostHook: `this.temp['mongoInsId'] = _.find(resp.data, o=>o.name === 'mongodb' && o.type === "MONGO_DB");`,
                    // @formatter:on
                },
                {
                    No: 1750,
                    Id: '51',
                    Doc: 'Y',
                    TestName: 'Create event with auto trigger instance mongodb > inventory > customers > SCHEMA_GET_ALL',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4052']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.triggerOnApis[0].instanceName = this.temp['mongoInsId'].name;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('eventAutoTrigger');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['eventId51'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1751,
                    Id: '52',
                    Doc: 'Y',
                    TestName: 'Add trigger to event',
                    Url: '/sites/am-events/$eventId',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4053']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.triggerOnApis[0].instanceName = this.temp['mongoInsId'].name;
                        body._id = this.temp['eventId51'];
                        finalUrl = finalUrl.replace('$eventId', this.temp['eventId51']);
                    `,
                    // @formatter:on
                },
                {
                    No: 1752,
                    Id: '53',
                    Doc: 'Y',
                    TestName: 'hit API mongodb > inventory > customers > SCHEMA_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1753,
                    Id: '54',
                    Doc: 'NA',
                    TestName: 'Check the trigger was hit or not',
                    Method: 'get',
                    Params: '/get-by-id/48964/customer_id',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql("Aron");
                        expect(resp.data.last_name).eql("Liliane");
                        expect(resp.data.customer_id).eql(48964);
                    `,
                    // @formatter:on
                },
                {
                    No: 1754,
                    Id: '54A',
                    TestName: 'Delete above event',
                    Url: '/sites/am-events/$event_id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$event_id', this.temp['eventId51']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('eventAutoTrigger');`,
                    // @formatter:on
                },
                {
                    TestName: 'Hit custom API and check event is triggered or not.',
                },
                {
                    No: 1755,
                    Id: '55',
                    Doc: 'NA',
                    TestName: 'Create custom API, when hit that event will trigger',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4054']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('autoEventTriggerCustom');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['55customId'] = resp.data.name;`,
                    // @formatter:on
                },
                {
                    No: 1756,
                    Id: '56',
                    Doc: 'NA',
                    TestName: 'Add new event that will execute when custom API call',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4055']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.triggerOnApis[0].customApiName = this.temp['55customId'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('eventAutoTriggerCustomApi');`,
                    // @formatter:on
                },
                {
                    No: 1757,
                    Id: '57',
                    Doc: 'NA',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/autoEventTriggerCustom',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1758,
                    Id: '58',
                    Doc: 'NA',
                    TestName: 'Check the trigger was hit or not',
                    Method: 'get',
                    Params: '/get-by-id/48964/customer_id',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.first_name).eql("Aron");
                        expect(resp.data.last_name).eql("Kadiya");
                        expect(resp.data.customer_id).eql(48964);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Hit system API and check event is triggered or not.',
                },
                {
                    No: 1759,
                    Id: '59',
                    Doc: 'NA',
                    TestName: 'Add new event that will execute when Encrypt_data system API call',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4056']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('eventAutoTriggerSystemApi');`,
                    // @formatter:on
                },
                {
                    No: 1760,
                    Id: '60',
                    Doc: 'NA',
                    TestName: 'Get Secret list',
                    Url: '/sites/secrets/query',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body = {"find": {"user": ST.g.adminUser._id,"active": true}}`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-60'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 1761,
                    Id: '61',
                    Doc: 'NA',
                    TestName: 'Use Encrypt_data system API to trigger event',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'Bhavesh',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                    `,
                    // @formatter:on
                },
                {
                    No: 1762,
                    Id: '62',
                    Doc: 'NA',
                    TestName: 'Check the trigger was hit or not',
                    Method: 'get',
                    Params: '/get-by-id/48964/customer_id',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        console.log(resp.data);
                        expect(resp.data.first_name).eql("Aron");
                        expect(resp.data.last_name).eql("Sathvara");
                        expect(resp.data.customer_id).eql(48964);
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'Run Pre/post hook code of Event on native process 63 to 67 for ticket 731',
                },
                {
                    No: 1763,
                    Id: '63',
                    Doc: 'NA',
                    TestName: 'Add new event that have two listener one has runOnNativeProcess:true and another have runOnNativeProcess:false',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8017']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('nativeRun');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-63'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1764,
                    Id: '64',
                    TestName: 'On the Encrypt data system call the above event is hitted',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'API Maker',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1765,
                    Id: '66',
                    TestName: 'Now get the redis keys which are set from the event listeners',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'nativeKey1',
                            'nativeKey2',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0]).eql('000');
                        expect(resp.data[1]).eql('111');
                    `,
                    // @formatter:on
                },
                {
                    No: 1766,
                    Id: '67',
                    TestName: 'Delete above added event',
                    Url: '/sites/am-events/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-63']);`,
                    // @formatter:on
                },
                {
                    TestName: 'Test noCycle:true in Event 68 to 72 for ticket 731',
                },
                {
                    No: 1767,
                    Id: '68',
                    TestName: 'Create new event. In listener code we created cycle but we provide noCycle:true so we did not get any error',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8018']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('cycleErrorEvent');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-68'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1768,
                    Id: '69',
                    TestName: 'On the Encrypt data system call the above event is hitted',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'API Maker',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1769,
                    Id: '71',
                    TestName: 'Get the console log and check the result',
                    // What the listener prints from calls it did not wait for arrives after its run : asked again until it is there.
                    RetryTillMillis: 10000,
                    Url: '/sites/instances/$admin_path/get-console-logs',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1770,
                    Id: '72',
                    TestName: 'Delete above added event',
                    Url: '/sites/am-events/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-68']);`,
                    // @formatter:on
                },
                {
                    No: 1771,
                    Id: '73',
                    TestName: 'Clear console logs',
                    Url: '/sites/instances/$admin_path/clear-console-logs',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'Test noCycle:false in Event for ticket 731',
                },
                {
                    No: 1772,
                    Id: '74',
                    TestName: 'Create new event. In listener code we created cycle but we provide noCycle:false so we will get error',
                    Url: '/sites/am-events',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8019']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('cycleErrorEvent');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['common-74'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1773,
                    Id: '75',
                    TestName: 'On the Encrypt data system call the above event is hitted',
                    Url: '/system-api/$admin_path/encrypt-data',
                    Body: {
                        data: 'API Maker',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1774,
                    Id: '77',
                    TestName: 'Get the console log and check the result',
                    Url: '/sites/instances/$admin_path/get-console-logs',
                    Method: 'get',
                    // The sandbox streams its console output to the backend on its own, there is nothing in the API
                    // response to wait on, so ask again until the line shows up.
                    RetryTillMillis: 10000,
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).contains('Duplicate API calls or cycle detected while calling api');`,
                    // @formatter:on
                },
                {
                    No: 1775,
                    Id: '78',
                    TestName: 'Delete above added event',
                    Url: '/sites/am-events/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['common-74']);`,
                    // @formatter:on
                },
                {
                    No: 1776,
                    Id: '79',
                    TestName: 'Clear console logs',
                    Url: '/sites/instances/$admin_path/clear-console-logs',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    TestName: 'An event and the clients of the WebSocket event of an API follow a successful call only : 80 to 91',
                },
                {
                    No: 6614,
                    Id: '80',
                    TestName: 'Token of the API user, for the WebSocket client',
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
                    PostHook: `this.temp['afterSuccessToken'] = resp.data.token;`,
                    // @formatter:on
                },
                {
                    No: 6626,
                    Id: '80A',
                    TestName: 'A customer, who signs in with the auth provider customers_token of the WebSocket event',
                    Url: '$url',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$url', '/schema/' + ST.g.adminUser.apiPath + '/mongodb/inventory/customers');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['afterSuccessPerson'] = { u: resp.data[0].first_name, p: resp.data[0].last_name };`,
                    // @formatter:on
                },
                {
                    No: 6627,
                    Id: '80B',
                    TestName: 'Token of that customer, for the WebSocket client',
                    Url: '/system-api/$admin_path/token',
                    Method: 'post',
                    Body: [
                        {
                            name: 'customers_token',
                            u: '',
                            p: '',
                        },
                    ],
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body[0].u = this.temp['afterSuccessPerson'].u;
                        body[0].p = this.temp['afterSuccessPerson'].p;
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['afterSuccessPersonToken'] = resp.data[0].token;`,
                    // @formatter:on
                },
                {
                    No: 6615,
                    Id: '81',
                    TestName: 'Custom API which fails when it is asked to : it throws, or it answers with the status it is given',
                    Url: '/sites/functions',
                    Body: {
                        apiDocs: '',
                        functionBasicInfo: `
                            import * as T from 'types';
                            let customApi: T.ICustomApiSettingsTypes = {
                                name: 'eventAfterSuccessOnly',
                                label: 'eventAfterSuccessOnly',
                                path: '/eventAfterSuccessOnly',
                                enableCaching: false,
                                requestMethod: T.ERequestMethod.POST,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                authProviders: []
                            };
                            module.exports = customApi;`,
                        functionCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                if (g.req.body.fail) throw new Error('This call fails on purpose');
                                if (g.req.body.status) g.res.statusCode = g.req.body.status;
                                return { marker: g.req.body.marker };
                            }
                            module.exports = main;`,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['afterSuccessApi'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6616,
                    Id: '82',
                    TestName: 'Event emitted on every call of that custom API : its listener notes the marker of the answer',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'eventAfterSuccessOnly',
                        isAutomaticallyTriggerOnApiHit: true,
                        user: '',
                        triggerOnApis: [
                            {
                                apiCategory: 'CUSTOM_APIS',
                                customApiName: 'eventAfterSuccessOnly',
                            },
                        ],
                        active: true,
                        eventListenerTimeoutInMinutes: 2,
                        apiCodeStr: '',
                        eventListeners: [
                            {
                                name: 'noteTheMarker',
                                eventListenerTimeoutInMinutes: 2,
                                runOnNativeProcess: false,
                                apiCodeStr: `
                                    import * as T from 'types';
                                    async function main(g: T.IAMGlobal) {
                                        const data = g.req.eventData && g.req.eventData.data;
                                        await g.sys.cache.setKey('eventAfterSuccessOnly_' + ((data && data.marker) || 'none'), 'emitted');
                                    };
                                    module.exports = main;
                                `,
                                id: 1,
                            },
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['afterSuccessEvent'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6617,
                    Id: '83',
                    TestName: 'WebSocket event of that custom API, for the customers who sign in',
                    Url: '/sites/web-socket-events',
                    Body: {
                        user: '',
                        apiCategory: 'CUSTOM_APIS',
                        customApiName: 'eventAfterSuccessOnly',
                        authProviders: ['customers_token'],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['afterSuccessWs'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 6618,
                    Id: '84',
                    TestName: 'No key of the listener is left from a run before',
                    Url: '/system-api/$admin_path/remove-redis-key',
                    Body: {
                        keys: [
                            'eventAfterSuccessOnly_none',
                            'eventAfterSuccessOnly_status400',
                            'eventAfterSuccessOnly_ok',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 6619,
                    Id: '85',
                    TestName: 'A client subscribes to the custom API, then a call which throws : it fails',
                    Url: '/custom-api/$admin_path/eventAfterSuccessOnly',
                    Body: {
                        fail: true,
                        marker: 'thrown',
                    },
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        // A WebSocket client of the API user and the customer, subscribed to the custom API : it notes what it is told.
                        const client = new WebSocket('ws://127.0.0.1:' + S.am.port + '/'
                            + '?x-am-authorization=' + encodeURIComponent(this.temp['afterSuccessToken'])
                            + '&x-am-user-authorization=' + encodeURIComponent(this.temp['afterSuccessPersonToken']));
                        const told = [];
                        this.temp['afterSuccessClient'] = client;
                        this.temp['afterSuccessTold'] = told;
                        const registered = await new Promise((resolve, reject) => {
                            const timer = setTimeout(() => reject(new Error('The WebSocket client was not registered in 10 s')), 10000);
                            client.onerror = () => { clearTimeout(timer); reject(new Error('The WebSocket client could not connect')); };
                            client.onmessage = (message) => {
                                const said = JSON.parse(message.data);
                                if (said.type === 'CONNECTED') {
                                    client.send(JSON.stringify({ objType: 'REGISTER', onEvents: [{ eventType: 'CUSTOM_APIS', apiName: 'eventAfterSuccessOnly', getEventData: true }] }));
                                } else if (said.type === 'REGISTER') {
                                    clearTimeout(timer);
                                    resolve(said.response);
                                } else if (said.type === 'NOTIFICATION') {
                                    told.push(said.response);
                                }
                            };
                        });
                        expect(registered.validOnEvents, JSON.stringify(registered)).to.have.lengthOf(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 6620,
                    Id: '86',
                    TestName: 'A call answered with the status 400 : it fails',
                    Url: '/custom-api/$admin_path/eventAfterSuccessOnly',
                    Body: {
                        status: 400,
                        marker: 'status400',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.marker).eql('status400');`,
                    // @formatter:on
                },
                {
                    No: 6621,
                    Id: '87',
                    TestName: 'A call which works',
                    Url: '/custom-api/$admin_path/eventAfterSuccessOnly',
                    Body: {
                        marker: 'ok',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.marker).eql('ok');`,
                    // @formatter:on
                },
                {
                    No: 6622,
                    Id: '88',
                    TestName: 'The listener ran and the client was told for the call which worked only',
                    Url: '/system-api/$admin_path/get-redis-key',
                    Body: {
                        keys: [
                            'eventAfterSuccessOnly_none',
                            'eventAfterSuccessOnly_status400',
                            'eventAfterSuccessOnly_ok',
                        ],
                    },
                    StatusCode: 200,
                    Success: true,
                    // The notification comes through Redis : the client may hear it a moment after the call.
                    RetryTillMillis: 5000,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data[0], 'the call which threw emitted the event').to.not.equal('emitted');
                        expect(resp.data[1], 'the call answered with 400 emitted the event').to.not.equal('emitted');
                        expect(resp.data[2], 'the call which worked did not emit the event').to.equal('emitted');
                        const told = this.temp['afterSuccessTold'].map(notification => notification.eventData);
                        expect(told).to.eql([{ marker: 'ok' }]);
                    `,
                    // @formatter:on
                },
                {
                    No: 6623,
                    Id: '89',
                    TestName: 'Delete the WebSocket event, once its client is closed',
                    Url: '/sites/web-socket-events/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        this.temp['afterSuccessClient'].close();
                        finalUrl = finalUrl + this.temp['afterSuccessWs'];
                    `,
                    // @formatter:on
                },
                {
                    No: 6624,
                    Id: '90',
                    TestName: 'Delete the event',
                    Url: '/sites/am-events/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['afterSuccessEvent']);`,
                    // @formatter:on
                },
                {
                    No: 6625,
                    Id: '91',
                    TestName: 'Delete the custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['afterSuccessApi']);`,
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
                    No: 1777,
                    Id: '1',
                    TestName: 'Save mysql Event',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'Mysql_Event',
                        user: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Mysql_Event");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['EventId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1778,
                    Id: '2',
                    TestName: 'Please provide event name.',
                    Url: '/sites/am-events',
                    Body: {
                        name: '',
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid event name. Event name can not contain another event name.");`,
                    // @formatter:on
                },
                {
                    No: 1779,
                    Id: '3',
                    TestName: 'Please provide unique event name.',
                    Url: '/sites/am-events',
                    Body: {
                        name: 'Mysql_Event',
                        user: '',
                    },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide valid event name. Event name can not contain another event name.");`,
                    // @formatter:on
                },
                {
                    No: 1780,
                    Id: '4',
                    TestName: 'Please provide event listener name.',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1011']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['EventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide event listener name.");`,
                    // @formatter:on
                },
                {
                    No: 1781,
                    Id: '5',
                    TestName: 'Method not allowed.',
                    Url: '/sites/am-events/$admin_path',
                    StatusCode: 404,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['EventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Method not allowed.");`,
                    // @formatter:on
                },
                {
                    No: 1782,
                    Id: '6',
                    TestName: 'No ID Found',
                    Url: '/sites/am-events/622b3ed492795b115c312345',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['EventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(null);`,
                    // @formatter:on
                },
                {
                    No: 1783,
                    Id: '7',
                    TestName: 'Please provide version number.',
                    Url: '/sites/am-events/$admin_path?select=_id',
                    Method: 'PUT',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body2').default['1012']();`,
                    // @formatter:on
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['EventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql("Please provide version number.");`,
                    // @formatter:on
                },
                {
                    No: 1784,
                    Id: '8',
                    TestName: 'Delete Event',
                    Url: '/sites/am-events/$admin_path',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        finalUrl = finalUrl.replace('$admin_path', this.temp['EventId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['EventId']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['EventId'];`,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
