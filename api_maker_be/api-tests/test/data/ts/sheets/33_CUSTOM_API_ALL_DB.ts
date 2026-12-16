import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'CUSTOM API ALL DB',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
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
                    No: 3098,
                    Id: '1',
                    TestName: 'Get totalCount and get original response',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1247']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        if (tab.tabSettings.ins==="mongodb") {
                            body.functionCode = body.functionCode.replace("$instanceName","mongodb");
                            body.functionCode = body.functionCode.replace("$instanceName","mongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMongodb");
                        } else if (tab.tabSettings.ins==="mysql_8") {
                            body.functionCode = body.functionCode.replace("$instanceName","mysql_8");
                            body.functionCode = body.functionCode.replace("$instanceName","mysql_8");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMysql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMysql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMysql");
                        } else if (tab.tabSettings.ins==="postgresql") {
                            body.functionCode = body.functionCode.replace("$instanceName","postgresql");
                            body.functionCode = body.functionCode.replace("$instanceName","postgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountPostgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountPostgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountPostgresql");
                        } else if (tab.tabSettings.ins==="mariadb") {
                            body.functionCode = body.functionCode.replace("$instanceName","mariadb");
                            body.functionCode = body.functionCode.replace("$instanceName","mariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountMariadb");
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins==="mongodb") { expect(resp.data.name).eql('GetOriginalResponseTotalCountMongodb');}
                        else if (tab.tabSettings.ins==="mysql_8") { expect(resp.data.name).eql('GetOriginalResponseTotalCountMysql');}
                        else if (tab.tabSettings.ins==="postgresql") { expect(resp.data.name).eql('GetOriginalResponseTotalCountPostgresql');}
                        else if (tab.tabSettings.ins==="mariadb") { expect(resp.data.name).eql('GetOriginalResponseTotalCountMariadb');}
                    `,
                    // @formatter:on
                },
                {
                    No: 3099,
                    Id: '2',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/$CaName',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        if (tab.tabSettings.ins==="mongodb") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountMongodb');}
                        else if (tab.tabSettings.ins==="mysql_8") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountMysql');}
                        else if (tab.tabSettings.ins==="postgresql") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountPostgresql');}
                        else if (tab.tabSettings.ins==="mariadb") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountMariadb');}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hello).eql('world');
                        expect(resp.data).to.have.any.key('getValue');
                        expect(resp.data).to.have.any.key('getValue1');
                        // x-am-meta is answered to the admin panel only : a call of the code gets no meta.
                        expect(resp.data.getValue).to.not.have.any.key('meta');
                        expect(resp.data.getValue1.success).true;
                    `,
                    // @formatter:on
                },
                {
                    No: 3100,
                    Id: '3',
                    TestName: 'Get totalCount and get original response, we throw error and continue the execution',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1247']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body.user = ST.g.adminUser._id.toString();
                        if (tab.tabSettings.ins==="mongodb") {
                            body.functionCode = body.functionCode.replace("$instanceName","mongodb1");
                            body.functionCode = body.functionCode.replace("$instanceName","mongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMongodb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMongodb");
                        } else if (tab.tabSettings.ins==="mysql_8") {
                            body.functionCode = body.functionCode.replace("$instanceName","mysql_81");
                            body.functionCode = body.functionCode.replace("$instanceName","mysql_8");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMysql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMysql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMysql");
                        } else if (tab.tabSettings.ins==="postgresql") {
                            body.functionCode = body.functionCode.replace("$instanceName","postgresql1");
                            body.functionCode = body.functionCode.replace("$instanceName","postgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorPostgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorPostgresql");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorPostgresql");
                        } else if (tab.tabSettings.ins==="mariadb") {
                            body.functionCode = body.functionCode.replace("$instanceName","mariadb1");
                            body.functionCode = body.functionCode.replace("$instanceName","mariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMariadb");
                            body.functionBasicInfo = body.functionBasicInfo.replace("$customApiName","GetOriginalResponseTotalCountErrorMariadb");
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins==="mongodb") { expect(resp.data.name).eql('GetOriginalResponseTotalCountErrorMongodb');}
                        else if (tab.tabSettings.ins==="mysql_8") { expect(resp.data.name).eql('GetOriginalResponseTotalCountErrorMysql');}
                        else if (tab.tabSettings.ins==="postgresql") { expect(resp.data.name).eql('GetOriginalResponseTotalCountErrorPostgresql');}
                        else if (tab.tabSettings.ins==="mariadb") { expect(resp.data.name).eql('GetOriginalResponseTotalCountErrorMariadb');}
                    `,
                    // @formatter:on
                },
                {
                    No: 3101,
                    Id: '4',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/$CaName',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        if (tab.tabSettings.ins==="mongodb") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountErrorMongodb');}
                        else if (tab.tabSettings.ins==="mysql_8") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountErrorMysql');}
                        else if (tab.tabSettings.ins==="postgresql") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountErrorPostgresql');}
                        else if (tab.tabSettings.ins==="mariadb") { finalUrl = finalUrl.replace('$CaName', 'GetOriginalResponseTotalCountErrorMariadb');}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.hello).eql('world');
                        expect(resp.data).to.have.any.key('getValue');
                        expect(resp.data).to.have.any.key('getValue1');
                        expect(resp.data.getValue).to.not.have.key('meta');
                        expect(resp.data.getValue.errors[0].message).contain('Instance with name');
                        expect(resp.data.getValue1.success).true;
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
                method: 'get',
            },
            tests: [],
        },
    ],
};

export default data;
