import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'LOG PROFILE TABLE AND MIGRATION',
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
                    No: 1834,
                    Id: '1',
                    TestName: 'Delete AM Log',
                    Url: '/sites/logs/user-logs/clear',
                    Body: {
                        adminId: '61cc24a6fb93b52f84476a4f',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 1835,
                    Id: '2',
                    TestName: 'Create Log [4 That Hit Post API]',
                    Url: '/schema/$admin_path/$mysql_admin/inventory/cities/save-single-or-multiple?select=&deep=',
                    Body: {
                        city_name: 'Jaypur',
                        state_id: 420,
                    },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        finalUrl = finalUrl.replace('$mysql_admin', ST.g.instances.mysql_8.name);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.city_name).eql("Jaypur");
                        expect(resp.data.state_id).eql(420);
                        expect(resp.statusCode).eql(201);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['logCheckId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1836,
                    Id: '3',
                    TestName: 'Get AM Log',
                    Url: '/sites/logs/query',
                    Body: {
                        find: {
                            user: '',
                        },
                        select: {
                            createdAt: 1,
                            level: 1,
                            'meta.executionTime': 1,
                        },
                        sort: {
                            _id: -1,
                        },
                        limit: 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1837,
                    Id: '4',
                    TestName: 'Get All Inventory Data',
                    Url: '/schema/$admin_path/mysql_8/inventory/cities',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);
                        expect(resp.statusCode).eql(200);
                    `,
                    // @formatter:on
                },
                {
                    No: 1838,
                    Id: '5',
                    TestName: 'Refresh AM Log Data',
                    Url: '/sites/logs/query',
                    Body: {
                        find: {
                            user: '',
                            _id: {
                                $gt: '624c3fb2f34b322a2b2aa2f9',
                            },
                        },
                        select: {
                            createdAt: 1,
                            level: 1,
                            'meta.executionTime': 1,
                        },
                        sort: {
                            _id: -1,
                        },
                        limit: 10000,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.find.user = ST.g.adminUser._id.toString();

                        finalUrl = finalUrl.replace('$admin_path', this.temp['devloperOneId']);

                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.success).eql(true);


                    `,
                    // @formatter:on
                },
                {
                    No: 1839,
                    Id: '6',
                    TestName: 'Delete AM Log',
                    Url: '/sites/logs/user-logs/clear',
                    Body: {
                        adminId: '61cc24a6fb93b52f84476a4f',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data).eql(true);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `delete this.temp['logCheckId'];`,
                    // @formatter:on
                },
                {
                    No: 1840,
                    Id: '7',
                    TestName: 'Create System Migration',
                    Url: '/sites/databases-migration',
                    Body: {
                        name: 'Maria_Mig_1',
                        order: 1,
                        label: 'Maria_Mig_1',
                        isScriptExecuted: null,
                        user: '',
                        dbMigrationScriptCode: `
                            import * as T from 'types';

                            /**
                             * [req, res, sys] are global objects available.
                             */
                            async function main() {
                                // Place your API code here.
                                return { hello: 'Maria_Mig_1' };
                            };
                            module.exports = main;
                        `,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Maria_Mig_1");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['SysMigId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1841,
                    Id: '8',
                    TestName: 'Get Above System Migration',
                    Url: '/sites/databases-migration/$migId',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                        finalUrl = finalUrl.replace('$migId', this.temp['SysMigId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("Maria_Mig_1");`,
                    // @formatter:on
                },
                {
                    No: 1842,
                    Id: '9',
                    TestName: 'Update Above System Migration',
                    Url: '/sites/databases-migration/$migId?select=_id',
                    Method: 'PUT',
                    Body: {
                        _id: '625505d28179085915d742bc',
                        name: 'Maria_Mig_1',
                        label: 'Maria_Mig_1_Update',
                        dbMigrationScriptCode: `
                            import * as T from 'types';

                            /**
                             * [req, res, sys] are global objects available.
                             */
                            async function main() {
                                // Place your API code here.
                                return { hello: 'Maria Mig 1 Update' };
                            };
                            module.exports = main;
                        `,
                        dbMigrationScriptCodeJS: `
                            "use strict";
                            Object.defineProperty(exports, "__esModule", { value: true });
                            /**
                             * [req, res, sys] are global objects available.
                             */
                            async function main() {
                                // Place your API code here.
                                return { hello: 'Maria_Mig_1' };
                            }
                            ;
                            module.exports = main;
                        `,
                        order: 1,
                        user: '',
                        isScriptExecuted: true,
                        isLocked: false,
                        active: true,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                        finalUrl = finalUrl.replace('$migId', this.temp['SysMigId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql(this.temp['SysMigId']);`,
                    // @formatter:on
                },
                {
                    No: 1843,
                    Id: '10',
                    TestName: 'Get Above System Migration',
                    Url: '/sites/databases-migration/$migId',
                    Method: 'GET',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                        finalUrl = finalUrl.replace('$migId', this.temp['SysMigId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.label).eql("Maria_Mig_1_Update");`,
                    // @formatter:on
                },
                {
                    No: 1844,
                    Id: '11',
                    TestName: 'Delete Above System Migration',
                    Url: '/sites/databases-migration/$migId',
                    Method: 'DELETE',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();

                        finalUrl = finalUrl.replace('$migId', this.temp['SysMigId']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.label).eql("Maria_Mig_1_Update");`,
                    // @formatter:on
                },
                {
                    TestName: '12 to 16 for ticket 419',
                },
                {
                    No: 1845,
                    Id: '12',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    Body: {
                        name: 'partial_log_profile',
                        isDefault: true,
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
                    Validate: `expect(resp.data.name).eql("partial_log_profile");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['plpId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1846,
                    Id: '13',
                    TestName: 'Create new custom API which will be select for log',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4048']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("logProfileCheck");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['customId13'] = resp.data.name;
                        this.temp['custom13ID'] = resp.data._id;
                    `,
                    // @formatter:on
                },
                {
                    No: 1847,
                    Id: '14',
                    TestName: 'Update above log profile with add above custom API id added',
                    Url: '/sites/log-profile/$profile_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$profile_id", this.temp['plpId']);
                        body._id = this.temp['plpId'];
                        body.queryParams.customApiNames.push(this.temp['customId13']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.queryParams.customApiNames.length).gte(1);`,
                    // @formatter:on
                },
                {
                    No: 1848,
                    Id: '15',
                    TestName: 'Use above 13 number custom API to check logs',
                    Url: '/custom-api/$admin_path/logProfileCheck',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1849,
                    Id: '16',
                    TestName: 'Get logs and check for above custom API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.category === 'CUSTOM_APIS' && o.customApiName === "logProfileCheck")).customApiName).eql(this.temp['customId13']);`,
                    // @formatter:on
                },
                {
                    No: 1850,
                    Id: '17',
                    TestName: 'Create Custom API to get event, system API, Instace-db-col ids',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4051']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        body.functionCode = body.functionCode.replace('635cc93714878da2ae669f7b',this.temp['customId13']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("getIds");`,
                    // @formatter:on
                },
                {
                    No: 1851,
                    Id: '18',
                    TestName: 'Use above custom API',
                    Url: '/custom-api/$admin_path/getIds',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['ids18'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1852,
                    Id: '19',
                    TestName: 'Update above log profile with add above system, event, instance-db-col ids added',
                    Url: '/sites/log-profile/$profile_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$profile_id", this.temp['plpId']);
                        body._id = this.temp['plpId'];
                        body.queryParams.collectionNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}\`);
                        body.queryParams.databaseNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}\`);
                        body.queryParams.instanceNames.push(this.temp['ids18'].insName);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].apiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].schemaApiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].schemaCountApiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].genCountApiId}\`);
                        body.queryParams.systemApiNames.push(this.temp['ids18'].systemId);
                        body.queryParams.eventNames.push(this.temp['ids18'].savedEventId);
                    `,
                    // @formatter:on
                },
                {
                    No: 1853,
                    Id: '20',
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
                    PostHook: `this.temp['common-1'] = resp.data[0];`,
                    // @formatter:on
                },
                {
                    No: 1854,
                    Id: '20A',
                    TestName: 'Use System API and below check logs',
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
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['encrypt-data'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1855,
                    Id: '20B',
                    TestName: 'Get logs and check for above system API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.category === 'SYSTEM_APIS' && o.systemApiName === "Encrypt data")).systemApiName).eql(this.temp['ids18'].systemName);`,
                    // @formatter:on
                },
                {
                    No: 1856,
                    Id: '21',
                    TestName: 'Call mongodb > inventory > customers > SCHEMA_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1857,
                    Id: '21A',
                    TestName: 'Call mongodb > inventory > customers > GEN_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema", "gen");`,
                    // @formatter:on
                },
                {
                    No: 1858,
                    Id: '21B',
                    TestName: 'Get logs and check for above GEN_GET_ALL API log. We will not get SCHEMA_GET_ALL API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    TestName: '22 to 28C for ticket 559',
                },
                {
                    No: 1859,
                    Id: '22',
                    TestName: 'Create new custom API With pre-hook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4068']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("customAPIPreHookTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['customIdPreHook'] = resp.data._id;
                        this.temp['customNamePreHook'] = resp.data.name;
                    `,
                    // @formatter:on
                },
                {
                    No: 1860,
                    Id: '22A',
                    TestName: 'Create new custom API With post-hook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4069']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("customAPIPostHookTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['customIdPostHook'] = resp.data._id;
                        this.temp['customNamePostHook'] = resp.data.name;
                    `,
                    // @formatter:on
                },
                {
                    No: 1861,
                    Id: '22B',
                    TestName: 'Create new custom API With pre&post hook',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4070']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("customAPIBothHookTest");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['customIdBothHook'] = resp.data._id;
                        this.temp['customNameBothHook'] = resp.data.name;
                    `,
                    // @formatter:on
                },
                {
                    No: 1862,
                    Id: '23',
                    TestName: 'Update above custom api & respected instance api for log profile',
                    Url: '/sites/log-profile/$profile_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$profile_id", this.temp['plpId']);
                        body._id = this.temp['plpId'];
                        body.queryParams.collectionNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}\`);
                        body.queryParams.databaseNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}\`);
                        body.queryParams.instanceNames.push(this.temp['ids18'].insName);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].apiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].schemaApiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].schemaCountApiId}\`);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].genCountApiId}\`);
                        body.queryParams.customApiNames.push(this.temp['customNamePreHook']);
                        body.queryParams.customApiNames.push(this.temp['customNamePostHook']);
                        body.queryParams.customApiNames.push(this.temp['customNameBothHook']);
                        body.queryParams.systemApiNames.push(this.temp['ids18'].systemId);
                        body.queryParams.systemApiNames.push(this.temp['ids18'].decryptDataId);
                        body.queryParams.eventNames.push(this.temp['ids18'].savedEventId);
                        body.queryParams.customApiNames.push(this.temp['customId13']);
                        body.systemApisLog= {[this.temp['ids18'].systemId]: {saveResponseInLog: true},[this.temp['ids18'].decryptDataId]: {saveResponseInLog: true}};
                        body.eventLog={[this.temp['ids18'].savedEventId]:{saveResponseInLog:true}};
                        body.functionsLog={[this.temp['customId13']]:{saveResponseInLog:true}};
                    `,
                    // @formatter:on
                },
                {
                    No: 1863,
                    Id: '24',
                    TestName: 'Use above 22 number custom API to check logs',
                    Url: '/custom-api/$admin_path/customAPIPreHookTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customAPIPreHookTestID'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1864,
                    Id: '24A',
                    TestName: 'Use above 22 number custom API to check logs',
                    Url: '/custom-api/$admin_path/customAPIPostHookTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customAPIPostHookTestID'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1865,
                    Id: '24AA',
                    TestName: 'Use above 22 number custom API to check logs',
                    Url: '/custom-api/$admin_path/customAPIBothHookTest',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customAPIBothHookTestID'] = resp.data;`,
                    // @formatter:on
                },
                {
                    No: 1866,
                    Id: '24B',
                    TestName: 'Get logs and check for above Custom API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect((_.find(resp.data, o=>o.customApiName === 'customAPIPreHookTest')).logs).contains("Main custom api [customAPIPreHookTest] log");
                        expect((_.find(resp.data, o=>o.customApiName === 'customAPIPostHookTest')).logs).contains("Main custom api [customAPIPostHookTest] log");
                        expect((_.find(resp.data, o=>o.customApiName === 'customAPIBothHookTest')).logs).contains("Main custom api [customAPIBothHookTest] log");
                    `,
                    // @formatter:on
                },
                {
                    No: 1867,
                    Id: '25',
                    TestName: 'Add Pre/Post Hooks > customers > inventory> GEN_POST_COUNT',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4071']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.apiId).eql("GEN_POST_COUNT");
                        expect(resp.data.preHooks.length).gte(1);
                        expect(resp.data.postHooks.length).gte(1);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hook-25'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1868,
                    Id: '25A',
                    TestName: 'Call mongodb > inventory > customers > GEN_POST_COUNT',
                    Method: 'post',
                    Params: '/count',
                    Body: {
                        find: {
                            pincode: 100050,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace("schema", "gen");`,
                    // @formatter:on
                },
                {
                    No: 1869,
                    Id: '25C',
                    TestName: 'Get logs and check for above instance Gen API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.instanceApiName === 'GEN_POST_COUNT')).logs).contains("Total records");`,
                    // @formatter:on
                },
                {
                    No: 1870,
                    Id: '26',
                    TestName: 'Add Pre/Post Hooks > customers > inventory> SCHEMA_GET_ALL',
                    Url: '/sites/instance-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4072']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.instanceName = this.getInstanceNameForTestCase(tab, sheetSettings);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log("Schema Gen api Pre-hook & Post-hook Added");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['hook-26'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1871,
                    Id: '26A',
                    TestName: 'Call mongodb > inventory > customers > SCHEMA_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1872,
                    Id: '26C',
                    TestName: 'Get logs and check for above instance Schema getall API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.instanceApiName === 'SCHEMA_GET_ALL')).logs).contains("PreHook Of: SCHEMA_GET_ALL");`,
                    // @formatter:on
                },
                {
                    No: 1873,
                    Id: '27',
                    TestName: 'Add Pre/Post Hooks SystemApi > Decrypt_Data',
                    Url: '/sites/system-api-hooks',
                    Method: 'post',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log("System api Decrypt_Data > Pre-hook & Post-hook Added");`,
                    // @formatter:on
                },
                {
                    No: 1874,
                    Id: '27A',
                    TestName: 'Call SystemApi > Decrypt_Data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1875,
                    Id: '27B',
                    TestName: 'Use above 27A number system API to check logs',
                    Url: '/system-api/$admin_path/decrypt-data',
                    Body: {
                        data: 'Test',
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
                    No: 1876,
                    Id: '27D',
                    TestName: 'Get logs and check for above Decrypt data system API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.systemApiName === 'Decrypt data')).logs).contains("PreHook Of: DECRYPT_DATA");`,
                    // @formatter:on
                },
                {
                    No: 1877,
                    Id: '28',
                    TestName: 'Create new custom API For Emit Event',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4074']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql("customAPIEmitEvent");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['customIdEmitEvent'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1878,
                    Id: '28A',
                    TestName: 'Use above 28 number custom API to check logs',
                    Url: '/custom-api/$admin_path/customAPIEmitEvent',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1879,
                    Id: '28C',
                    TestName: 'Get logs and check for above system API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.systemApiName === 'Emit event')).logs).contains("logEvent > logEvent_List1 >  Log");`,
                    // @formatter:on
                },
                {
                    No: 1880,
                    Id: '28D',
                    TestName: 'Delete all above logs',
                    Url: '/sites/logs/user-logs/clear',
                    Body: {
                        adminId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    TestName: '29 to 41 for ticket 573',
                },
                {
                    No: 1881,
                    Id: '29A',
                    TestName: 'Call mongodb > inventory > customers > SCHEMA_POST_COUNT',
                    Method: 'post',
                    Params: '/count',
                    Body: {
                        find: {
                            pincode: 100050,
                        },
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1882,
                    Id: '29C',
                    TestName: 'Get logs and check for above instance Gen API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.instanceApiName === 'SCHEMA_POST_COUNT')).reqPayload).contains("pincode");`,
                    // @formatter:on
                },
                {
                    No: 1883,
                    Id: '29D',
                    TestName: 'Clear all log From Log Profile',
                    Url: '/sites/logs/user-logs/clear',
                    Method: 'post',
                    Body: {
                        adminId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1884,
                    Id: '30A',
                    TestName: 'Use above 13 number custom API to check logs',
                    Url: '/custom-api/$admin_path/logProfileCheck',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                },
                {
                    No: 1885,
                    Id: '30C',
                    TestName: 'Get logs and check for above Custom API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.customApiName === 'logProfileCheck')).resPayload.data.hello).eql("Log Profile Check");`,
                    // @formatter:on
                },
                {
                    No: 6491,
                    Id: '30Cx',
                    TestName: 'Clear all log From Log Profile',
                    Url: '/sites/logs/user-logs/clear',
                    Method: 'post',
                    Body: {
                        adminId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1886,
                    Id: '31A',
                    TestName: 'Call SystemApi > Decrypt_Data',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1887,
                    Id: '31B',
                    TestName: 'Use above 27A number system API to check logs',
                    Url: '/system-api/$admin_path/decrypt-data',
                    Body: {
                        data: 'Test',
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
                    No: 1888,
                    Id: '31D',
                    TestName: 'Get logs and check for above Decrypt data system API log',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect((_.find(resp.data, o=>o.systemApiName === 'Emit event')).reqPayload).contains(":true,");`,
                    // @formatter:on
                },
                {
                    No: 1889,
                    Id: '32',
                    TestName: 'Clear all log From Log Profile',
                    Url: '/sites/logs/user-logs/clear',
                    Method: 'post',
                    Body: {
                        adminId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1890,
                    Id: '33',
                    TestName: 'Delete pre&post hook custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['customIdBothHook']);`,
                    // @formatter:on
                },
                {
                    No: 1891,
                    Id: '34',
                    TestName: 'Delete pre hook custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['customIdPreHook']);`,
                    // @formatter:on
                },
                {
                    No: 1892,
                    Id: '35',
                    TestName: 'Delete post hook custom api',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['customIdPostHook']);`,
                    // @formatter:on
                },
                {
                    No: 1893,
                    Id: '36',
                    TestName: 'Delete Log profile check custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['custom13ID']);`,
                    // @formatter:on
                },
                {
                    No: 1894,
                    Id: '37',
                    TestName: 'Delete Emit event custom API',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['customIdEmitEvent']);`,
                    // @formatter:on
                },
                {
                    No: 1895,
                    Id: '38',
                    TestName: 'Delete Event logEvent',
                    Url: '/sites/am-events/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['ids18'].savedEvent_id);`,
                    // @formatter:on
                },
                {
                    No: 1896,
                    Id: '39',
                    TestName: 'Delete Log Profile',
                    Url: '/sites/log-profile/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['plpId']);`,
                    // @formatter:on
                },
                {
                    No: 1897,
                    Id: '40',
                    TestName: 'delete 25 number test case hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['hook-25'];`,
                    // @formatter:on
                },
                {
                    No: 1898,
                    Id: '41',
                    TestName: 'delete 26 number test case hook',
                    Url: '/sites/instance-api-hooks/',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl + this.temp['hook-26'];`,
                    // @formatter:on
                },
                {
                    TestName: '42 to 54 for ticket 673',
                },
                {
                    No: 1899,
                    Id: '42',
                    // Keep the scheduler on its daily interval for now, so it cannot remove the logs of 45 to 47
                    // while 49 is counting them. Test 50 switches it to every 5 seconds to check the removal itself.
                    TestName: 'Set \'Max logs save count\' and \'Log Remove Scheduler\' in root user setting',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        logRemoveSchedulerInterval: '0 0 0 * * *',
                        maxLogsCount: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1900,
                    Id: '43',
                    TestName: 'Save new log profile',
                    Url: '/sites/log-profile',
                    Body: {
                        name: 'partial_log_profile',
                        isDefault: true,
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
                    Validate: `expect(resp.data.name).eql("partial_log_profile");`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['plpId'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 1901,
                    Id: '44',
                    TestName: 'Update above log profile with add, instance-db-col ids added',
                    Url: '/sites/log-profile/$profile_id',
                    Method: 'put',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4049']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace("$profile_id", this.temp['plpId']);
                        body._id = this.temp['plpId'];
                        body.queryParams.collectionNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}\`);
                        body.queryParams.databaseNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}\`);
                        body.queryParams.instanceNames.push(this.temp['ids18'].insName);
                        body.queryParams.supportedApiNames.push(\`\${this.temp['ids18'].insName}:\${this.temp['ids18'].dbId}:\${this.temp['ids18'].colId}:\${this.temp['ids18'].apiId}\`);
                    `,
                    // @formatter:on
                },
                {
                    No: 1902,
                    Id: '45',
                    TestName: 'Call mongodb > inventory > customers > GEN_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl.replace('schema','gen');`,
                    // @formatter:on
                },
                {
                    No: 1903,
                    Id: '46',
                    TestName: 'Call mongodb > inventory > customers > GEN_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl.replace('schema','gen');`,
                    // @formatter:on
                },
                {
                    No: 1904,
                    Id: '47',
                    TestName: 'Call mongodb > inventory > customers > GEN_GET_ALL',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl=finalUrl.replace('schema','gen');`,
                    // @formatter:on
                },
                {
                    No: 1905,
                    Id: '49',
                    TestName: 'Get logs',
                    Url: '/sites/logs/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    // The 3 calls above are logged, plus anything else the profile matches, so only check that we are
                    // above 'maxLogsCount' (2). 51 checks that the scheduler brings it back down to exactly that.
                    Validate: `expect(resp.data.length).gte(3);`,
                    // @formatter:on
                },
                {
                    No: 1906,
                    Id: '50',
                    TestName: 'Now let the \'Log Remove Scheduler\' run every 5 seconds',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        logRemoveSchedulerInterval: '*/5 * * * * *',
                        maxLogsCount: 2,
                    },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 1907,
                    Id: '51',
                    TestName: 'Get logs, the log remove scheduler (*/5 seconds, set in 42) brings them down to maxLogsCount',
                    Url: '/sites/logs/query',
                    // The scheduler is the only thing that can trim these and a cron run has nothing to wait on, so
                    // ask again until it has run instead of sleeping for a guessed amount of time.
                    RetryTillMillis: 20000,
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body4').default['4050']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.find.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.length).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 1908,
                    Id: '52',
                    TestName: 'Clear all log From Log Profile',
                    Url: '/sites/logs/user-logs/clear',
                    Method: 'post',
                    Body: {
                        adminId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.adminId = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                },
                {
                    No: 1909,
                    Id: '53',
                    TestName: 'Delete Log Profile',
                    Url: '/sites/log-profile/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id',this.temp['plpId']);`,
                    // @formatter:on
                },
                {
                    No: 1910,
                    Id: '54',
                    TestName: 'Reset \'Max logs save count\' and \'Log Remove Scheduler\' in root user setting',
                    Url: '/sites/root-user-settings/set-root-user-settings',
                    Method: 'put',
                    Body: {
                        logRemoveSchedulerInterval: '',
                        maxLogsCount: 100000,
                    },
                    StatusCode: 200,
                    Success: true,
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
