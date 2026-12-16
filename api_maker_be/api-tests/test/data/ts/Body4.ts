import * as mongodb from 'mongodb';
import S from '../../../Settings';
import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';
import { TEST_CASE_MOCK_METHODS } from '../../../src/app/enums/shared/ETestCaseMockMethods';

/** A custom API which gives its code 1 second (`customApiTimeoutInSeconds`), and whose code takes 3 : in its sandbox, or on the native process. */
function timedCustomApi(name: string, native: boolean): ICustomApi_P {
    return <ICustomApi_P>{
        apiDocs: '',
        functionBasicInfo: `
            import * as T from 'types';
            let customApi: T.ICustomApiSettingsTypes = {
                name: '${name}',
                label: '${name}',
                path: '/${name}',
                enableCaching: false,
                requestMethod: T.ERequestMethod.POST,
                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                authProviders: [],
                customApiTimeoutInSeconds: 1,
                runOnNativeProcess: ${native},
            };module.exports = customApi;`,
        // language=JavaScript
        functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                await new Promise((done) => setTimeout(done, 3000));
                return { late: true };
            }
            module.exports = main;
        `,
    };
}

class Body4 {
    4000() { // 34_OTHERS_ALL_DB > (COMMON:5)
        return [
            {
                id: 600,
                country_name: 'Iran',
            },
            {
                id: 601,
                country_name: 'AHMEDABAD',
            },
        ];
    }

    4001() { // 19_CUSTOM_APIS  > (NEGATIVE_TESTING:39)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'errorCodeCustomApi',
                    label: 'errorCodeCustomApi',
                    path: '/errorCodeCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.logger.log("This log must be print");
                topFun();
                return {hello: 'world'};
            }
            module.exports = main;
            function topFun() {
                secondFun();
            }
            `,
        };
    }

    4002() { // 19_CUSTOM_APIS  > (NEGATIVE_TESTING:41)
        return {
            name: 'errorCodeSecret',
            isDefault: null,
            user: '',
            // language=JavaScript
            keysCode: `import * as T from 'types';
                let Secret: T.ISecretType | any = {
                    common: {
                        hashingAlgorithm: 'SHA256',
                        apiUserPasswords: {
                            default: '12345'
                        }
                    }
                };
                topFun();
                function topFun() {secondFun();}
                module.exports = Secret;
            `,
        };
    }

    4003() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:43)
        return {
            instanceName: ST.g.instances.mongodb.name,
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            // language=JS
            instanceApiSettingCode: `import * as T from 'types';
                        let instanceColSetting: T.IInstanceApiSettingsTypes = {
                            enableCaching: false,
                            amCanUseQueryApi: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                        };
                        topFun();
                        function topFun() {
                            secondFun();
                        }
                        module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    4004() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:44)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            amCanUseQueryApi: false,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                topFun();
                                function topFun() {
                                    secondFun();
                                }
                                return { hello: 'world' };
                            };
                            module.exports = main;
                    `,
                    _id: '630069340e35f5c1a02bcf41',
                },
            ],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    4005() { // 22_UTILITY > (COMMON:1)
        return {
            utilityClassCode: `
                        class OneeUtility {
                            add(x: number, y: number) {return x + y;}
                            multi(x: number, y: number) {console.log('multi method call 3');return x * y;}
                        }
                        let temp = new OneeUtility();
                        export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `
                        class OneeUtility {
                            add(x: number, y: number) {return x + y;}
                            multi(x: number, y: number) {console.log('multi method call 3');return x * y;}
                        }
                        let temp = new OneeUtility();
                        export = temp;
                    `,
                    isLocked: false,
                },
            ],
            user: '',
            name: 'OneeUtility',
            folderPath: 'utils/',
        };
    }

    4009() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:48)
        return {
            apiId: 'ENCRYPT_DATA',
            sysApiSettingCode: `import * as T from 'types';
                            let systemApi: T.ISystemApiSettingsTypes = {
                                enableCaching: true,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            };
                            (null).split(',');
                            module.exports = systemApi;
            `,
            user: '',
        };
    }


    4012() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:52)
        return {
            name: 'Italy',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: `class Italy {
                                    add(x: number, y: number) {return x + y;}
                                }
                                (null).split(',');
                                let temp = new Italy();
                                export = temp;`,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `class Italy {
                                    add(x: number, y: number) {return x + y;}
                                }
                                (null).split(',');
                                let temp = new Italy();
                                export = temp;`,
                },
            ],
        };
    }

    4013() { // 19_CUSTOM_APIS  > (NEGATIVE_TESTING:53)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'utilityClassWithErrorCode',
                    label: 'utilityClassWithErrorCode',
                    path: '/utilityClassWithErrorCode',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                import * as italy from 'utils/Italy'
                async function main(g: T.IAMGlobal) {
                    italy.add(1,1);
                    return { hello: result };
                }
                module.exports = main;
            `,
        };
    }

    4016() { // 19_CUSTOM_APIS > (COMMON:171)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'createSharedValues',
                    label: 'createSharedValues',
                    path: '/createSharedValues',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    g.shared.counter = 1;
                    g.shared.item = 56;
                    return { shared: g.shared };
                };
                module.exports = main;
            `,
        };
    }

    4017() { // 19_CUSTOM_APIS > (COMMON:173)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [],
            postHooks: [{
                name: 'postHook1',
                isActive: true,
                hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.res.output[0].counter = g.shared.counter;
                            g.res.output[0].item = g.shared.item;
                        };
                        module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    4018() { // 19_CUSTOM_APIS  > (COMMON:177)
        return <ICustomApi_P>{
            settings: {
                sandbox: {
                    sandboxCount: 4,
                    // A save of `settings.sandbox` replaces it as a whole : the packages of the account (test_admin_user.json5) stay with it,
                    // the custom APIs of the later sheets import them.
                    environments: S.resolveJson5(ST.json.test_admin_user).settings.sandbox.environments,
                },
            },
        };
    }

    4019() { // 19_CUSTOM_APIS > (COMMON:178)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'toCreateNewSandbox',
                    label: 'toCreateNewSandbox',
                    path: '/toCreateNewSandbox',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    g.logger.log("logs");
                    return "" ;
                }
                module.exports = main;
            `,
        };
    }

    4023() { // 19_CUSTOM_APIS > (COMMON:187)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'metaNotComeIfItIsNotInCache',
                    label: 'metaNotComeIfItIsNotInCache',
                    path: '/metaNotComeIfItIsNotInCache',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: 'world' };
                }
                module.exports = main;
            `,
        };
    }

    4024() { // 24_USERS_AND_PERMISSION > (COMMON:40)
        return {
            email: 'tata@example.com',
            name: 'TCS',
            password: 'tata',
            userType: 'ADMIN',
            apiPath: 'tata',
        };
    }

    4025() { // 19_CUSTOM_APIS > (COMMON:193)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'useUnDefaultSecret',
                    label: 'useUnDefaultSecret',
                    path: '/useUnDefaultSecret',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let connectionStringMongodb = await g.sys.system.getSecret("common.connectionString.mongodb");
                    let connectionStringRedis = await g.sys.system.getSecret("common.connectionString.redis");
                    let commonSecret = await g.sys.system.getSecret("common.secret");
                    return {connectionStringMongodb, connectionStringRedis, commonSecret};
                };
                module.exports = main;
            `,
        };
    }

    4026() { // 19_CUSTOM_APIS > (COMMON:195)
        return {
            find: {
                user: '',
                active: true,
            },
            limit: 1,
            select: {
                name: 1,
                path: 1,
            },
        };
    }

    4027() { // 19_CUSTOM_APIS > (COMMON:196)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: '$name',
                    label: '$label',
                    path: '$path',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return {hello: "world"};
                }
                module.exports = main;
            `,
        };
    }

    4028() { // 27_OTHERS > (COMMON:83)
        return {
            name: 'admin83',
            email: 'admin83@example.com',
            password: 'admin83',
            apiPath: 'admin83',
            userType: 'ADMIN',
        };
    }

    4029() { // 27_OTHERS > (COMMON:83)
        return {
            find: {
                user: '',
                active: true,
            },
            select: {
                name: 1,
                active: 1,
            },
        };
    }

    4031() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (COMMON:35)
        return {
            state_id: {
                id: 201,
                state_name: 'GUJARAT-2',
                country_id: {
                    id: 301,
                    country_name: 'INDIA-2',
                },
            },
            id: 102,
            city_name: 'RAJKOT-2',
        };
    }

    4032() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (COMMON:39)
        return {
            state_id: {
                id: 201,
                state_name: 'GUJARAT',
                country_id: {
                    id: 301,
                    country_name: 'INDIA',
                },
            },
            id: 102,
            city_name: 'RAJKOT',
        };
    }

    4033() { // 19_CUSTOM_APIS > (COMMON:198)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPIBodyValueTest',
                    label: 'customAPIBodyValueTest',
                    path: '/customAPIBodyValueTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.body;
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return g.req.body;}; module.exports = main;",
                    apiCodeStrJS: '',
                    isActive: false,
                    preHooks: [
                        {
                            name: 'double it',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let arr: number[] = g.req.body;
                                    arr[0] = arr[0] * 2;
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: 'multiply by 10',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let arr: number[] = g.req.body;
                                    arr[0] = arr[0] * 10;
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                    postHooks: [],
                },
            ],
        };
    }

    4034() { // 24_USERS_AND_PERMISSION > (COMMON:49)
        return {
            name: 'admin89',
            email: 'admin89@example.com',
            password: 'U2FsdGVkX1/46lfg4o2J3QdqJGXFlKflHVfUGnVTTNc=',
            userType: 'ADMIN',
            apiPath: 'admin89',
        };
    }

    4035() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:15)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'pull',
                    path: 'hobbies',
                    queryToRemove: 'traveling',
                },
                {
                    operation: 'pull',
                    path: 'distances',
                    queryToRemove: 9.67,
                },
            ],
        };
    }

    4036() { // 15_ARRAY_OPERATIONS_TEST > (NEGATIVE_TESTING:1,2,6,7)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'address',
                    dataToPush: [
                        {
                            City: 'Delhi',
                        },
                    ],
                },
            ],
        };
    }

    4037() { // 15_ARRAY_OPERATIONS_TEST > (NEGATIVE_TESTING:3,8)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'pull',
                    path: 'address',
                    queryToRemove: [
                        {
                            City: 'Delhi',
                        },
                    ],
                },
            ],
        };
    }

    4038() { // 15_ARRAY_OPERATIONS_TEST > (NEGATIVE_TESTING:4,9)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'pullAll',
                    path: 'address',
                    dataToPull: [
                        {
                            City: 'Delhi',
                        },
                    ],
                },
            ],
        };
    }

    4039() { // 15_ARRAY_OPERATIONS_TEST > (NEGATIVE_TESTING:5,10) (COMMON:17)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'pop',
                    path: 'address',
                    direction: 1,
                },
            ],
        };
    }

    4040() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:16)
        return {
            find: {
                customer_id: 1,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 501,
                            birth_year: 2000,
                        },
                    ],
                },
            ],
        };
    }

    4041() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:19)
        return {
            find: {
                customer_id: 4,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 555,
                            birth_year: 666,
                            country_id: {
                                id: 309,
                                country_name: 'COLOMBO',
                            },
                        },
                    ],
                },
            ],
        };
    }

    4042() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:21)
        return {
            find: {
                customer_id: 4,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'hobbies',
                    dataToPush: [
                        {
                            age: 999,
                            birth_year: 2500,
                        },
                        4896,
                        ['data_type'],
                        true,
                        45.55,
                    ],
                },
            ],
        };
    }

    4043() { // 18_GEN_DB_INSTANCE_APIS > (COMMON:52)
        return {
            customer_id: 9988,
            ages: [
                {
                    age: 15,
                    birth_year: 1989,
                    country_id: 789,
                },
                50,
                60,
            ],
            hobbies: ['biking'],
            distances: [34.57],
            address: 'Oman',
        };
    }

    4044() { // 18_GEN_DB_INSTANCE_APIS > (COMMON:53)
        return {
            find: {
                ages: [
                    {
                        age: 15,
                        birth_year: 1989,
                        country_id: 789,
                    },
                    50,
                    60,
                ],
            },
        };
    }

    4045() { // 18_GEN_DB_INSTANCE_APIS > (COMMON:55)
        return [
            {
                $match: {
                    ages: [
                        {
                            age: 15,
                            birth_year: 1989,
                            country_id: 789,
                        },
                        50,
                        60,
                    ],
                },
            },
        ];
    }

    4047() { // 7_QUERY > (MONGODB:11)
        return {
            deep: [
                {
                    s_key: 'company_id',
                    t_key: '_id',
                    t_col: 'mobile_companies',
                    deep: [
                        {
                            s_key: 'store',
                            t_key: '_id',
                            t_col: 'mobile_stores',
                        },
                    ],
                },
            ],
        };
    }

    4048() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'logProfileCheck',
                    label: 'logProfileCheck',
                    path: '/logProfileCheck',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return {hello: "Log Profile Check"};
                }
                module.exports = main;
            `,
        };
    }

    4049() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:14)
        return {
            _id: '',
            user: ST.g.adminUser._id,
            name: 'partial_log_profile',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {},
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allApis: false,
                allFunctions: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
            },
            queryParams: {
                instanceNames: [],
                databaseNames: [],
                collectionNames: [],
                supportedApiNames: [],
                customApiNames: [],
                systemApiNames: [],
                webSocketEventNames: [],
                eventNames: [],
                schedulersIds: [],
            },
        };
    }

    4050() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:16)
        return {
            find: {
                user: '',
            },
            select: {},
            sort: {
                _id: -1,
            },
            limit: 10000,
        };
    }

    4051() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:17)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'getIds',
                    label: 'getIds',
                    path: '/getIds',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                import * as _ from 'lodash';
                async function main(g: T.IAMGlobal) {
                    const commonHeader = { 'authorization': 'abcd_6666666666' };

                    let getAllInstance = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/query",
                        method: "POST",
                        body: { "find": { "user": "${ST.g.adminUser._id.toString()}", "active": 1 }, "select": { "name": 1 } },
                        headers: commonHeader
                    })).body;
                    let insId = (_.find(getAllInstance.data, o => o.name === "mongodb"))._id;
                    let insName = (_.find(getAllInstance.data, o => o.name === "mongodb")).name;

                    let getAllDatabases = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/get-databases",
                        method: "POST",
                        body: { instanceIds: [insId] },
                        headers: commonHeader
                    })).body.data[0];
                    let dbId = (_.find(getAllDatabases, o => o.db === "inventory")).db;

                    let getAllCollections = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/get-collections",
                        method: "POST",
                        body: [{ "instanceName": insName, "database": "inventory" }],
                        headers: commonHeader
                    })).body.data[0];
                    let colId = (_.find(getAllCollections, o => o.name === "customers")).name;

                    let getAllAPIs = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/instance-api-list",
                        method: "POST",
                        body: [{"name": "customers","type": "collection","instanceName": insName,"databaseName": "inventory","schemaIsGenerated": true}],
                        headers: commonHeader
                    })).body.data;
                    let apiId = (_.find(getAllAPIs, o => o.id === "GEN_GET_ALL")).instanceApiName;
                    let schemaApiId = (_.find(getAllAPIs, o => o.id === "SCHEMA_GET_ALL")).instanceApiName;
                    let genCountApiId = (_.find(getAllAPIs, o => o.id === "GEN_POST_COUNT")).instanceApiName;
                    let schemaCountApiId = (_.find(getAllAPIs, o => o.id === "SCHEMA_POST_COUNT")).instanceApiName;

                    let getAllSystemAPIs = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/system-api-list",
                        method: "POST",
                        body: {},
                        headers: commonHeader
                    })).body.data;
                    let systemId = (_.find(getAllSystemAPIs, o => o.id === "ENCRYPT_DATA")).id;
                    let systemName = (_.find(getAllSystemAPIs, o => o.id === "ENCRYPT_DATA")).name;
                    let decryptDataId = (_.find(getAllSystemAPIs, o => o.id === "DECRYPT_DATA")).id;

                    // save new events
                    let savedEvent = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/am-events",
                        method: "POST",
                        body: {
                            "name": "logEvent",
                            "isAutomaticallyTriggerOnApiHit": true,
                            "user": "${ST.g.adminUser._id.toString()}",
                            "eventListenerTimeoutInMinutes": null,
                            "apiCodeStr": "import * as T from 'types'; import * as db from 'db-interfaces'; async function main(g: T.IAMGlobal) { return {hello: 'world'}; }; module.exports = main;",
                            "eventListeners": [
                                {
                                    name: "logEvent_List1",
                                    eventListenerTimeoutInMinutes: null,
                                    apiCodeStr: \`import * as T from 'types';
                                    import * as db from 'db-interfaces';

                                    async function main(g: T.IAMGlobal) {
                                        g.logger.log('logEvent > logEvent_List1 >  Log');

                                        let getAllGen = await g.sys.db.gen.getAllGen({
                                            instance: "mongodb",
                                            database: "inventory",
                                            collection: "customers"
                                        })

                                        g.logger.log('logEvent > logEvent_List1 >  Log Start');
                                        g.logger.log(getAllGen);
                                        g.logger.log('logEvent > logEvent_List1 >  Log End');

                                        return { hello: 'world' };
                                    };
                                    module.exports = main;\`,
                                    id: 0
                                }
                            ],
                            "triggerOnApis": [
                                {
                                    "apiCategory": "INSTANCES",
                                    "instanceName": insName,
                                    "databaseName": "inventory",
                                    "collectionName": "customers",
                                    "instanceApiName": "SCHEMA_GET_ALL"
                                },
                                {
                                    "apiCategory": "CUSTOM_APIS",
                                    "customApiName": "logProfileCheck"
                                },
                                {
                                    "apiCategory": "SYSTEM_APIS",
                                    "systemApiName": "ENCRYPT_DATA"
                                },
                                {
                                    "apiCategory": "INSTANCES",
                                    "instanceName": insName,
                                    "databaseName": "inventory",
                                    "collectionName": "customers",
                                    "apiName": "SCHEMA_POST_COUNT"
                                }
                            ]
                        },
                        headers: commonHeader
                    })).body.data;
                    let savedEventId = savedEvent.name;
                    let savedEvent_id = savedEvent._id;
                    return { insName, dbId, colId, apiId, systemId, systemName, savedEventId, schemaApiId, genCountApiId, decryptDataId, schemaCountApiId, savedEvent_id };
                }
                module.exports = main;
            `,
        };
    }

    4052() { // 23_ALL_EVENTS > (COMMON:51)
        return {
            name: 'eventAutoTrigger',
            isAutomaticallyTriggerOnApiHit: true,
            user: '',
            triggerOnApis: [
                {
                    apiCategory: 'INSTANCES',
                    instanceName: '',
                    databaseName: 'inventory',
                    collectionName: 'customers',
                    instanceApiName: 'SCHEMA_GET_ALL',
                },
            ],
        };
    }

    4053() { // 23_ALL_EVENTS > (COMMON:52)
        return {
            name: 'eventAutoTrigger',
            _id: '',
            isAutomaticallyTriggerOnApiHit: true,
            user: '',
            triggerOnApis: [
                {
                    apiCategory: 'INSTANCES',
                    instanceName: '',
                    databaseName: 'inventory',
                    collectionName: 'customers',
                    instanceApiName: 'SCHEMA_GET_ALL',
                },
            ],
            active: true,
            eventListenerTimeoutInMinutes: 2,
            id: 28,
            apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.saveSingleOrMultiple({
                                    instance: "mongodb",
                                    collection: "customers",
                                    database: "inventory",
                                    saveData: {
                                        "first_name": "Aron",
                                        "last_name": "Liliane",
                                        "phone": "9133617969",
                                        "last_update": "2022-10-18T19:22:22.952Z",
                                        "pincode": 26514,
                                        "shipping_id": 95737,
                                        "customer_id": 48964
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                })
                            };
                            module.exports = main;
            `,
            eventListeners: [
                {
                    name: 'autoT',
                    eventListenerTimeoutInMinutes: 2,
                    apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.saveSingleOrMultiple({
                                    instance: "mongodb",
                                    collection: "customers",
                                    database: "inventory",
                                    saveData: {
                                        "first_name": "Aron",
                                        "last_name": "Liliane",
                                        "phone": "9133617969",
                                        "last_update": "2022-10-18T19:22:22.952Z",
                                        "pincode": 26514,
                                        "shipping_id": 95737,
                                        "customer_id": 48964
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                })
                            };
                            module.exports = main;`,
                    id: 28,
                },
            ],
        };
    }

    4054() { // 23_ALL_EVENTS > (COMMON:55)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'autoEventTriggerCustom',
                    label: 'autoEventTriggerCustom',
                    path: '/autoEventTriggerCustom',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return "";
                }
                module.exports = main;
            `,
        };
    }

    4055() { // 23_ALL_EVENTS > (COMMON:56)
        return {
            name: 'eventAutoTriggerCustomApi',
            isAutomaticallyTriggerOnApiHit: true,
            user: '',
            triggerOnApis: [
                {
                    apiCategory: 'CUSTOM_APIS',
                    customApiName: '',
                },
            ],
            active: true,
            eventListenerTimeoutInMinutes: 2,
            id: 28,
            apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.updateById({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    id: 48964,
                                    primaryKey: "customer_id",
                                    updateData: {
                                        "last_name": "Kadiya"
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                });
                            };
                            module.exports = main;
            `,
            eventListeners: [
                {
                    name: 'autoT',
                    eventListenerTimeoutInMinutes: 2,
                    apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.updateById({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    id: 48964,
                                    primaryKey: "customer_id",
                                    updateData: {
                                        "last_name": "Kadiya"
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                });
                            };
                            module.exports = main;
                            `,
                    id: 28,
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let tokenUser = await g.sys.system.getToken({
                                        u: "testApiUser", p: "12345"
                                    });
                                    await g.sys.db.updateById({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "customers",
                                        id: 48964,
                                        primaryKey: "customer_id",
                                        updateData: {
                                            "last_name": "Kadiya"
                                        },
                                        headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                    });
                                };
                                module.exports = main;
                                `,
                            isActive: true,
                            _id: '64acf0bf7f2ec9a5d4516f15',
                        },
                    ],
                },
            ],
        };
    }

    4056() { // 23_ALL_EVENTS > (COMMON:59)
        return {
            name: 'eventAutoTriggerSystemApi',
            isAutomaticallyTriggerOnApiHit: true,
            user: '',
            triggerOnApis: [
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'ENCRYPT_DATA',
                },
            ],
            active: true,
            eventListenerTimeoutInMinutes: 2,
            id: 28,
            apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.updateById({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    id: 48964,
                                    primaryKey: "customer_id",
                                    updateData: {
                                        "last_name": "Sathvara"
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                });
                            };
                            module.exports = main;
            `,
            eventListeners: [
                {
                    name: 'autoT',
                    eventListenerTimeoutInMinutes: 2,
                    apiCodeStr: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let tokenUser = await g.sys.system.getToken({
                                    u: "testApiUser", p: "12345"
                                });
                                await g.sys.db.updateById({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    id: 48964,
                                    primaryKey: "customer_id",
                                    updateData: {
                                        "last_name": "Sathvara"
                                    },
                                    headers: { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token },
                                });
                            };
                            module.exports = main;
                            `,
                    id: 28,
                },
            ],
        };
    }

    4058() { // 3_BULK_INSERT_POST > (MONGODB:4)
        return {
            address: '394 Genevieve Island',
            ages: [
                90,
                {
                    age: 83231,
                    birth_year: 99630,
                    country_id: 'Berkshire',
                },
                100,
            ],
            customer_id: 18088,
            distances: [
                19444,
            ],
            hobbies: [
                'ipsum',
                'qui',
            ],
        };
    }

    4059() { // 19_CUSTOM_APIS > (COMMON:200)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'enableCachingTrue',
                    label: 'enableCachingTrue',
                    path: '/enableCachingTrue',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return "Bhavesh";
                }
                module.exports = main;
            `,
        };
    }

    4060() { // 7_QUERY > (COMMON:54)
        return {
            deep: [
                {
                    s_key: 'owner_id',
                    t_instance: '',
                    t_db: 'inventory',
                    t_col: 'customers',
                    t_key: 'customer_id',
                },
            ],
            limit: 1,
        };
    }

    4061() { // 40_TEST_CASES_FEATURE > (COMMON:1)
        return {
            name: 'TC_CUSTOM_API_1',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'CUSTOM_APIS',
            customApiName: 'sleepTime', // It is any custom API _id, here given random _id
            testCaseCode: `
                import * as T from 'types';
                import * as assert from 'node:assert';
                module.exports = [{
                    name: 'TC_1',
                    code: async (g: T.IAMGlobal) => {
                        let result = await g.sys.db.getAll({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "customers"
                        });
                        assert.equal(result.length, 1);
                    }
                },{
                    name: 'TC_2',
                    code: async (g: T.IAMGlobal) => {
                        let result = await g.sys.db.getById({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "products",
                            "id": 3,
                            "primaryKey": "owner_id"
                        });
                        assert.equal(result.owner_id, 3);
                    }
                }];
            `,
            mocks: [
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'object',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: `
                        [
                            {
                                "_id": "60ae24c8c37cd955cc144162",
                                "first_name": "bhavesh",
                                "last_name": null,
                                "customer_id": 84967,
                                "phone": null,
                                "last_update": null,
                                "pincode": null,
                                "shipping_id": null
                            }
                        ]
                    `,
                },
            ],
        };
    }

    4062() { // 19_CUSTOM_APIS > (COMMON:203)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeInCustomApi',
                    label: 'contentTypeInCustomApi',
                    path: '/contentTypeInCustomApi',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let result = [];
                    let contentTypes = [
                        'application/json',
                        'text/xml',
                        'text/yaml',
                        'text/plain',
                        'text/html',
                        'application/octet-stream'
                    ];
                    for (let item of contentTypes) {
                        result.push({ [item]: await saveData(g, item, contentTypes.indexOf(item)) });
                    }
                    await deleteData(g);
                    return result;
                }
                async function saveData(g, contentType, phone) {
                    let phoneNumber = '90000392' + phone;
                    return await g.sys.db.saveSingleOrMultiple({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "customers",
                        saveData: {
                            "customer_id": 8952,
                            "first_name": "Bhavesh",
                            "last_name": "Jodie",
                            "phone": phoneNumber,
                            "last_update": "2021-09-23T06:39:45.000Z",
                            "pincode": 47285,
                            "shipping_id": 50846
                        },
                        headers: {
                            "x-am-content-type-response": contentType
                        }
                    });
                }
                async function deleteData(g: T.IAMGlobal) {
                    return await g.sys.db.removeByQuery({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "customers",
                        find: {
                            "customer_id": 8952
                        }
                    });
                }
                module.exports = main;
            `,
        };
    }

    4063() { // 40_TEST_CASES_FEATURE > (COMMON:3)
        return {
            name: 'TC_UTILITY_CLASS_1',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'OneUtility', // It is any utility class _id, here given random _id
            testCaseCode: `
                import * as T from 'types';
                import * as assert from 'node:assert';
                module.exports = [
                    {
                        name: 'TC_UC_Save',
                        code: async (g: T.IAMGlobal) => {
                            let tokenUser = await g.sys.system.getToken({
                                u: "testApiUser", p: "12345"
                            });
                            let result: any = await g.sys.db.saveSingleOrMultiple({
                                "instance": "mongodb",
                                "database": "inventory",
                                "collection": "customers",
                                "saveData": {
                                    "first_name": "Bhavesh",
                                    "last_name": "kadiya",
                                    "customer_id": 84967,
                                    "phone": 123420030423,
                                    "last_update": "2006-02-14T23:04:00.000Z",
                                    "pincode": 123432,
                                    "shipping_id": 3
                                },
                                "headers": { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token }
                            });
                            assert.strictEqual(result.first_name, "Bhavesh");
                        }
                    },
                    {
                        name: 'TC_UC_Delete',
                        code: async (g: T.IAMGlobal) => {
                            let tokenUser = await g.sys.system.getToken({
                                u: "testApiUser", p: "12345"
                            });
                            let result:any = await g.sys.db.removeByQuery({
                                "instance": "mongodb",
                                "database": "inventory",
                                "collection": "customers",
                                "find": {
                                    "customer_id": 84967
                                },
                                "headers": { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token }
                            });
                            assert.strictEqual(result.deletedRowsCount, 1);
                        }
                    }
                ];
            `,
            mocks: [],
        };
    }

    4064() { // 40_TEST_CASES_FEATURE > (COMMON:5)
        return {
            name: 'TC_UTILITY_CLASS_2',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'OneUtility', // It is any utility class _id, here given random _id
            testCaseCode: `
                import * as T from 'types';
                import * as assert from 'node:assert';
                module.exports = [
                    {
                        name: 'TC_UC_Save',
                        code: async (g: T.IAMGlobal) => {
                            let tokenUser = await g.sys.system.getToken({
                                u: "testApiUser", p: "12345"
                            });
                            let result: any = await g.sys.db.saveSingleOrMultiple({
                                "instance": "mongodb",
                                "database": "inventory",
                                "collection": "customers",
                                "saveData": {
                                    "first_name": "Bhavesh",
                                    "last_name": "kadiya",
                                    "customer_id": 84967,
                                    "phone": 10808423423,
                                    "last_update": "2006-02-14T23:04:00.000Z",
                                    "pincode": 123432,
                                    "shipping_id": 3
                                },
                                "headers": { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token }
                            });
                            assert.strictEqual(result, 101);
                        }
                    },
                    {
                        name: 'TC_UC_Delete',
                        code: async (g: T.IAMGlobal) => {
                            let tokenUser = await g.sys.system.getToken({
                                u: "testApiUser", p: "12345"
                            });
                            let result:any = await g.sys.db.removeByQuery({
                                "instance": "mongodb",
                                "database": "inventory",
                                "collection": "customers",
                                "find": {
                                    "customer_id": 84967
                                },
                                "headers": { 'authorization': 'abcd_6666666666', 'x-am-authorization': tokenUser.token }
                            });
                            assert.strictEqual(result.deletedRowsCount, 0);
                        }
                    }
                ];
            `,
            mocks: [
                {
                    method: 'SCHEMA_POST_BULK_INSERT',
                    mockReturnType: 'number',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: 101,
                },
            ],
        };
    }

    4065() { // 40_TEST_CASES_FEATURE > (COMMON:7)
        return {
            name: 'TC_CUSTOM_API_MULTI_MOCK',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'CUSTOM_API',
            customApiName: 'sleepTime', // It is any utility class _id, here given random _id
            // language=JavaScript
            testCaseCode: `
                import * as T from 'types';
                import * as assert from 'node:assert';
                module.exports = [{
                    name: 'MULTI_MOCK',
                    code: async (g: T.IAMGlobal) => {
                        let result = await g.sys.db.getAll({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "customers"
                        });
                        let result1 = await g.sys.db.getAll({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "products"
                        });
                        let result2 = await g.sys.db.getAll({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "orders"
                        });
                        assert.equal(result, 101);
                        assert.equal(result1, 202);
                        assert.equal(result2, true);
                    }
                }];
            `,
            mocks: [
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'object',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: 101,
                },
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'number',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "products"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: 202,
                },
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'boolean',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "orders"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: true,
                },
            ],
        };
    }

    4066() { // 40_TEST_CASES_FEATURE > (COMMON:9)
        return {
            name: 'ERROR_CHECK',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'CUSTOM_API',
            customApiName: 'sleepTime', // It is any custom class _id, here given random _id
            // language=JavaScript
            testCaseCode: `
                import * as T from 'types';
                module.exports = [{
                    name: 'ERROR_CHECK',
                    code: async (g: T.IAMGlobal) => {
                        await g.sys.db.getAll({
                            "database": "inventory",
                            "collection": "customers"
                        });
                    }
                }];
            `,
            mocks: [],
        };
    }

    4067() { // 40_TEST_CASES_FEATURE > (COMMON:11)
        return {
            name: 'MULTIPLE_SAME_MOCKS',
            user: '',
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'CUSTOM_API',
            customApiName: 'sleepTime', // It is any custom class _id, here given random _id
            // language=JavaScript
            testCaseCode: `
                import * as T from 'types';
                import * as assert from 'node:assert';
                module.exports = [{
                    name: 'MULTIPLE_MOCKS_SAME',
                    code: async (g: T.IAMGlobal) => {
                        let result = await g.sys.db.getAll({
                            "instance": "mongodb",
                            "database": "inventory",
                            "collection": "customers"
                        });
                        assert.strictEqual(result, 101);
                    }
                }];
            `,
            mocks: [
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'object',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: 101,
                },
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'number',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: 202,
                },
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'boolean',
                    conditionArr: [
                        {
                            type: 'object',
                            value: `{
                                    "instance": "mongodb",
                                    "database": "inventory",
                                    "collection": "customers"
                                }
                            `,
                        },
                    ],
                    mockReturnValue: true,
                },
            ],
        };
    }

    4068() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:22)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPIPreHookTest',
                    label: 'customAPIPreHookTest',
                    path: '/customAPIPreHookTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.body;
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                 import * as T from 'types';
                                 async function main(g: T.IAMGlobal) {
                                    g.logger.log("Main custom api [customAPIPreHookTest] log");
                                    return g.req.body;
                                 };
                                 module.exports = main;`,
                    apiCodeStrJS: '',
                    isActive: false,
                    preHooks: [
                        {
                            name: 'getAllFromCountries',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let getAll = await g.sys.db.gen.getAllGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "countries"
                                    })
                                    g.logger.log("Pre hook log from customAPIPreHookTest");
                                    g.logger.log(getAll);
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                    postHooks: [],
                },
            ],
        };
    }

    4069() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:22A)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPIPostHookTest',
                    label: 'customAPIPostHookTest',
                    path: '/customAPIPostHookTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.body;
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                 import * as T from 'types';
                                 async function main(g: T.IAMGlobal) {
                                    g.logger.log("Main custom api [customAPIPostHookTest] log");
                                    return g.req.body;
                                 };
                                 module.exports = main;`,
                    apiCodeStrJS: '',
                    isActive: false,
                    preHooks: [],
                    postHooks: [
                        {
                            name: 'getAllFromCities',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let getAll = await g.sys.db.gen.getAllGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "cities"
                                    })
                                    g.logger.log("Post hook log from customAPIPostHookTest");
                                    g.logger.log(getAll);
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                },
            ],
        };
    }

    4070() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:22B)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPIBothHookTest',
                    label: 'customAPIBothHookTest',
                    path: '/customAPIBothHookTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.body;
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                 import * as T from 'types';
                                 async function main(g: T.IAMGlobal) {
                                    g.logger.log("Main custom api [customAPIBothHookTest] log");
                                    return g.req.body;
                                 };
                                 module.exports = main;`,
                    apiCodeStrJS: '',
                    isActive: false,
                    preHooks: [
                        {
                            name: 'getAllFromCities',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let getAll = await g.sys.db.gen.getAllGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "cities"
                                    })
                                    g.logger.log("Pre hook log from customAPIPreHookTest");
                                    g.logger.log(getAll);
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                    postHooks: [
                        {
                            name: 'getAllFromCountries',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let getAll = await g.sys.db.gen.getAllGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "countries"
                                    })
                                    g.logger.log("Post hook log from customAPIPostHookTest");
                                    g.logger.log(getAll);
                                };
                                module.exports = main;
                            `,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                },
            ],
        };
    }

    4071() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:25)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'GEN_POST_COUNT',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getCountOfCountries = await g.sys.db.gen.countGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "countries"
                                    })
                                    g.logger.log("Total records : " + getCountOfCountries);
                                    g.logger.log("PreHook Of: GEN_POST_COUNT, Data: countries");
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getCountOfCities = await g.sys.db.gen.countGen({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "cities"
                                    })
                                    g.logger.log("Total records : " + getCountOfCities);
                                    g.logger.log("PostHook Of: GEN_POST_COUNT, Data: cities");
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
        };
    }

    4072() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:26)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getAllCountries = await g.sys.db.getAll({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "countries"
                                    })
                                    g.logger.log("PreHook Of: SCHEMA_GET_ALL, Data: countries");
                                    g.logger.log(getAllCountries);
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getAllCities = await g.sys.db.getAll({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "cities"
                                    })
                                    g.logger.log("PostHook Of: SCHEMA_GET_ALL, Data: cities");
                                    g.logger.log(getAllCities);
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
        };
    }

    4073() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:27)
        return {
            apiId: 'DECRYPT_DATA',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getAllCountries = await g.sys.db.getAll({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "customers"
                                    })
                                    g.logger.log("PreHook Of: DECRYPT_DATA, Data: countries");
                                    g.logger.log(getAllCountries);
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let getAllCities = await g.sys.db.getAll({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "cities"
                                    })
                                    g.logger.log("PostHook Of: DECRYPT_DATA, Data: cities");
                                    g.logger.log(getAllCities);
                                    return { hello: 'world' };
                                };
                                module.exports = main;`,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
        };
    }

    4074() { // 25_LOG_PROFILE_TABLE_AND_MIGRATION > (COMMON:28)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPIEmitEvent',
                    label: 'customAPIEmitEvent',
                    path: '/customAPIEmitEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.body;
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                 import * as T from 'types';
                                 async function main(g: T.IAMGlobal) {
                                    g.logger.log("Main custom api [customAPIEmitEvent] log Start");
                                    let emitEvent = await g.sys.system.emitEvent("logEvent","",["logEvent_List1"]);
                                    g.logger.log("Main custom api [customAPIEmitEvent] log End");
                                    return g.req.body;
                                 };
                                 module.exports = main;`,
                    apiCodeStrJS: '',
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                },
            ],
        };
    }

    // <editor-fold desc="48_TEST_RUNNER">

    /** 48_TEST_RUNNER > (COMMON:1) : a utility class with a branch and a method nothing calls, for the coverage. */
    4075() {
        // language=TypeScript
        const utilityClassCode = `class TestRunnerCalc {
    sign(n: number): string {
        if (n < 0) {
            return 'negative';
        }
        return 'positive';
    }

    unused(): string {
        return 'never';
    }
}
const temp = new TestRunnerCalc();
export = temp;
`;
        return {
            utilityClassCode,
            versions: [{
                version: '-1',
                name: 'Original',
                isActive: true,
                apiCodeStr: utilityClassCode,
                isLocked: false,
            }],
            user: '',
            name: 'TestRunnerCalc',
            folderPath: 'utils/',
        };
    }

    /** 48_TEST_RUNNER > (COMMON:2) : a custom API the tests run with g.sys.test.runCustomApi. */
    4076() {
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'trCounter',
                    label: 'trCounter',
                    path: '/trCounter',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=TypeScript
            functionCode: `import * as T from 'types';
import * as Calc from 'utils/TestRunnerCalc';

async function main(g: T.IAMGlobal) {
    const rows: any[] = await g.sys.db.getAll({ instance: 'mongodb', database: 'inventory', collection: 'customers' });
    g.logger.log('trCounter rows ' + rows.length);
    if (g.req.body.fail) {
        throw new Error('trCounter failed on purpose');
    }
    return { count: rows.length, sign: Calc.sign(rows.length) };
}
module.exports = main;
`,
        };
    }

    /** 48_TEST_RUNNER > (COMMON:3) : tests of the custom API, one of them fails on purpose. */
    4077() {
        return {
            name: 'TR_A',
            user: '',
            testCaseDescription: '[{"insert":"Tests of trCounter\\n"}]',
            testCaseType: 'CUSTOM_APIS',
            customApiName: 'trCounter',
            // language=TypeScript
            testCaseCode: `import * as T from 'types';
import * as assert from 'node:assert';
import * as Calc from 'utils/TestRunnerCalc';

module.exports = [{
    name: 'runs the api with a mock',
    mocks: [{ method: 'db.getAll', when: [{ collection: 'customers' }], return: [{ a: 1 }, { a: 2 }, { a: 3 }] }],
    code: async (g: T.IAMGlobal) => {
        const out = await g.sys.test.runCustomApi({ name: 'trCounter' });
        assert.deepStrictEqual(out, { count: 3, sign: 'positive' });
        assert.strictEqual(g.sys.test.calls('db.getAll').length, 1);
        const full = await g.sys.test.runCustomApi({ name: 'trCounter' }, true);
        assert.deepStrictEqual(full.logs, ['trCounter rows 3']);
    },
}, {
    name: 'the api throws',
    mocks: [{ method: 'db.getAll', return: [] }],
    code: async (g: T.IAMGlobal) => {
        await assert.rejects(g.sys.test.runCustomApi({ name: 'trCounter', body: { fail: true } }), /trCounter failed on purpose/);
    },
}, {
    name: 'utility class branch',
    code: async () => {
        assert.strictEqual(Calc.sign(-1), 'negative');
    },
}, {
    name: 'a failing assertion',
    code: async () => {
        assert.strictEqual(1, 2);
    },
}];
`,
            mocks: [],
        };
    }

    /** 48_TEST_RUNNER > (COMMON:4) : one small test per method which can be mocked, each with a mock written in code. */
    4078() {
        const tests: string[] = [];
        for (const method of TEST_CASE_MOCK_METHODS) {
            const isStream = method.name.indexOf('Stream') >= 0;
            const answer = isStream ? `['mocked:${method.id}', 'mocked:${method.id}:2']` : `'mocked:${method.id}'`;
            const call = this.trCallOf(method.name);
            if (isStream) {
                tests.push(`{
    name: '${method.name}',
    mocks: [{ method: '${method.name}', return: ${answer} }],
    code: async (g: T.IAMGlobal) => {
        const got: any[] = [];
        await ${call.replace('CB', '(row: any) => { got.push(row); }')};
        assert.deepStrictEqual(got, ${answer});
        assert.strictEqual(g.sys.test.calls('${method.id}').length, 1);
    },
}`);
            } else {
                tests.push(`{
    name: '${method.name}',
    mocks: [{ method: '${method.id}', return: ${answer} }],
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(await ${call}, ${answer});
        assert.strictEqual(g.sys.test.calls('${method.name}').length, 1);
    },
}`);
            }
        }
        return {
            name: 'TR_B',
            user: '',
            testCaseDescription: '[{"insert":"Every method which can be mocked\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'TestRunnerCalc',
            // language=TypeScript
            testCaseCode: `import * as T from 'types';
import * as assert from 'node:assert';

module.exports = [${tests.join(', ')}];
`,
            mocks: [],
        };
    }

    /** The call of one method of g.sys in a test : mocked before anything is validated, so the arguments only have to be there. */
    private trCallOf(name: string): string {
        const q = `{ instance: 'mongodb', database: 'inventory', collection: 'customers' }`;
        const custom: { [name: string]: string } = {
            'g.sys.system.encrypt': `g.sys.system.encrypt('data', <any>'AES', 'pass')`,
            'g.sys.system.decrypt': `g.sys.system.decrypt('data', <any>'AES', 'pass')`,
            'g.sys.system.hash': `g.sys.system.hash('data')`,
            'g.sys.system.getSecret': `g.sys.system.getSecret('secret-name')`,
            'g.sys.system.callExternalApi': `g.sys.system.callExternalApi(<any>{ url: 'http://127.0.0.1:1/never' })`,
            'g.sys.system.getToken': `g.sys.system.getToken(<any>{})`,
            'g.sys.system.executeQuery': `g.sys.system.executeQuery(<any>{ instance: 'mongodb', database: 'inventory', query: 'q' })`,
            'g.sys.system.emitEvent': `g.sys.system.emitEvent('tr-event', {})`,
            'g.sys.system.emitEventWS': `g.sys.system.emitEventWS('tr-event', {})`,
            'g.sys.cache.getKey': `g.sys.cache.getKey('tr-key')`,
            'g.sys.cache.setKey': `g.sys.cache.setKey('tr-key', 'v', 10)`,
            'g.sys.cache.removeKey': `g.sys.cache.removeKey('tr-key')`,
            'g.sys.cache.resetCacheCustomApis': `g.sys.cache.resetCacheCustomApis('trCounter')`,
            'g.sys.cache.resetCacheSystemApis': `g.sys.cache.resetCacheSystemApis('name')`,
        };
        if (custom[name]) return custom[name];
        if (name.indexOf('Stream') >= 0) return `${name}(<any>${q}, CB)`;
        if (name.startsWith('g.sys.db.')) return `${name}(<any>${q})`;
        return `${name}(<any>{})`;
    }

    /** 48_TEST_RUNNER > (COMMON:5) : a file which can not even be loaded. */
    4079() {
        return {
            name: 'TR_C',
            user: '',
            testCaseDescription: '[{"insert":"Broken on purpose\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'TestRunnerCalc',
            // language=TypeScript
            testCaseCode: `import * as Missing from 'utils/TestRunnerDoesNotExist';
module.exports = [{ name: 'never runs', code: async () => Missing }];
`,
            mocks: [],
        };
    }

    /** 48_TEST_RUNNER > (COMMON:6) : the mocks of the document (the mock dialog), with their conditions, next to real calls. */
    4080() {
        return {
            name: 'TR_D',
            user: '',
            testCaseDescription: '[{"insert":"Mocks of the document\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'TestRunnerCalc',
            // language=TypeScript
            testCaseCode: `import * as T from 'types';
import * as assert from 'node:assert';

module.exports = [{
    name: 'object condition : the matching call is mocked, the other one reaches the database',
    code: async (g: T.IAMGlobal) => {
        const mocked = await g.sys.db.getAll({ instance: 'mongodb', database: 'inventory', collection: 'customers' });
        assert.deepStrictEqual(mocked, [{ mocked: true }]);
        const real: any[] = await g.sys.db.getAll({ instance: 'mongodb', database: 'inventory', collection: 'products' });
        assert.ok(Array.isArray(real) && real.length > 0 && real[0].mocked === undefined);
        assert.strictEqual(g.sys.test.calls().length, 1);
    },
}, {
    name: 'number answer with a condition, and a real count',
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(await g.sys.db.count({ instance: 'mongodb', database: 'inventory', collection: 'orders' }), 7);
        const real = await g.sys.db.count({ instance: 'mongodb', database: 'inventory', collection: 'customers' });
        assert.strictEqual(typeof real, 'number');
        assert.notStrictEqual(real, 7);
    },
}, {
    name: 'string condition on a system API',
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(await g.sys.system.hash('abc'), 'hashed-abc');
    },
}, {
    name: 'cache key mocked',
    code: async (g: T.IAMGlobal) => {
        assert.deepStrictEqual(await g.sys.cache.getKey('k1'), { k1: 'v1' });
    },
}];
`,
            mocks: [{
                method: 'SCHEMA_GET_ALL',
                mockReturnType: 'object',
                conditionArr: [{
                    type: 'object',
                    value: JSON.stringify({ collection: 'customers' }),
                }],
                mockReturnValue: JSON.stringify([{ mocked: true }]),
            }, {
                method: 'SCHEMA_POST_COUNT',
                mockReturnType: 'number',
                conditionArr: [{
                    type: 'object',
                    value: JSON.stringify({ collection: 'orders' }),
                }],
                mockReturnValue: 7,
            }, {
                method: 'HASH_DATA',
                mockReturnType: 'string',
                conditionArr: [{
                    type: 'string',
                    value: 'abc',
                }],
                mockReturnValue: 'hashed-abc',
            }, {
                method: 'GET_REDIS_KEY',
                mockReturnType: 'object',
                conditionArr: [{
                    type: 'string',
                    value: 'k1',
                }],
                mockReturnValue: JSON.stringify({ k1: 'v1' }),
            }],
        };
    }

    /** 48_TEST_RUNNER : a slow test case, for the cancellations. */
    4081(name: string) {
        return {
            name,
            user: '',
            testCaseDescription: '[{"insert":"Slow on purpose\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'TestRunnerCalc',
            // language=TypeScript
            testCaseCode: `module.exports = [{
    name: 'takes its time',
    code: async () => {
        await new Promise(resolve => setTimeout(resolve, 1500));
    },
}];
`,
            mocks: [],
        };
    }

    4083() { // 19_CUSTOM_APIS > (COMMON:57) the time of a custom API (customApiTimeoutInSeconds), in its sandbox
        return timedCustomApi('timedCustomApi', false);
    }

    4084() { // 19_CUSTOM_APIS > (COMMON:60) the time of a custom API (customApiTimeoutInSeconds), on the native process
        return timedCustomApi('timedCustomApiNative', true);
    }

    /**
     * 48_TEST_RUNNER > (COMMON:6.1) : what a mock answers besides a value : errors, as many times as it says, the whole
     * answer of a call, a function of the test ; a condition which matches inside objects ; the mocks of the document
     * which fail the call and answer a number of calls.
     */
    4085() {
        return {
            name: 'MOCKS_E',
            user: '',
            testCaseDescription: '[{"insert":"Errors, times, functions and conditions inside objects\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'TestRunnerCalc',
            // language=TypeScript
            testCaseCode: `import * as T from 'types';
import * as assert from 'node:assert';

const ORDERS = { instance: 'mongodb', database: 'inventory', collection: 'orders' };

module.exports = [{
    name: 'a condition matches inside objects',
    mocks: [{ method: 'db.query', when: [{ collection: 'orders', find: { status: 'paid' } }], return: [{ id: 1 }] }],
    code: async (g: T.IAMGlobal) => {
        assert.deepStrictEqual(await g.sys.db.query(<any>{ ...ORDERS, find: { status: 'paid', total: { $gt: 5 } } }), [{ id: 1 }]);
        assert.strictEqual(g.sys.test.calls('db.query').length, 1);
    },
}, {
    name: 'an error once, then a value',
    mocks: [
        { method: 'db.count', error: { message: 'busy', code: 503 }, times: 1 },
        { method: 'db.count', return: 4 },
    ],
    code: async (g: T.IAMGlobal) => {
        await assert.rejects(g.sys.db.count(<any>ORDERS), (errors: any) => errors[0].code === 503 && errors[0].message === 'busy');
        assert.strictEqual(await g.sys.db.count(<any>ORDERS), 4);
        assert.strictEqual(g.sys.test.calls('db.count').length, 2);
    },
}, {
    name: 'the whole answer of a mocked call',
    mocks: [{ method: 'system.hash', error: 'no hash' }, { method: 'db.count', return: 9 }],
    code: async (g: T.IAMGlobal) => {
        assert.deepStrictEqual(await g.sys.system.hash('x', true), <any>{ success: false, statusCode: 500, errors: [{ code: 500, message: 'no hash' }] });
        assert.deepStrictEqual(await g.sys.db.count(<any>ORDERS, true), <any>{ success: true, statusCode: 200, data: 9 });
    },
}, {
    name: 'the mocks of the document : a number of calls, then an error',
    code: async (g: T.IAMGlobal) => {
        assert.strictEqual(await g.sys.cache.getKey('mocks-e'), 'first');
        await assert.rejects(g.sys.cache.getKey('mocks-e'), (errors: any) => errors[0].code === 429 && errors[0].message === 'Slow down');
    },
}, {
    name: 'a function answers, and fails the call',
    code: async (g: T.IAMGlobal) => {
        g.sys.test.mock({ method: 'db.getById', return: (query: any) => ({ id: query.id, double: query.id * 2 }) });
        g.sys.test.mock({ method: 'db.removeById', return: () => { throw [{ code: 409, message: 'kept' }]; } });
        assert.deepStrictEqual(await g.sys.db.getById(<any>{ ...ORDERS, id: 21 }), { id: 21, double: 42 });
        await assert.rejects(g.sys.db.removeById(<any>{ ...ORDERS, id: 1 }), (errors: any) => errors[0].code === 409);
    },
}];
`,
            mocks: [{
                method: 'GET_REDIS_KEY',
                mockReturnType: 'string',
                conditionArr: [{
                    type: 'string',
                    value: 'mocks-e',
                }],
                mockReturnValue: 'first',
                times: 1,
            }, {
                method: 'GET_REDIS_KEY',
                mockReturnType: 'error',
                conditionArr: [],
                mockReturnValue: JSON.stringify({ message: 'Slow down', code: 429 }),
            }],
        };
    }

    // </editor-fold>
}

const temp = new Body4();
export default temp;
