import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';

class Body6 {
    6000() { // 34_OTHERS_ALL_DB  > (COMMON:18)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_POST_QUERY',
            postHooks: [{
                name: 'post1',
                isActive: true,
                hookCode: `
                    import * as T from 'types';
                    async function main(g: T.IAMGlobal) {
                        await g.sys.cache.setKey("Samsung", "Galaxy");
                    };
                    module.exports = main;
                `,
                _id: '63bfdf7b503bfd47ea9bad0d',
            }],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("Apple", "Watch");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6069() { // 34_OTHERS_ALL_DB > (COMMON:21A)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'deepFromCode',
                    label: 'deepFromCode',
                    path: '/deepFromCode',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    // What the deep of the API before left in the cache goes first.
                    await g.sys.cache.removeKey('Apple');
                    await g.sys.cache.removeKey('Samsung');
                    const rows: any[] = await g.sys.db.getAll({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'products',
                        queryParams: { deep: [{ s_key: 'owner_id', t_col: 'customers', t_key: 'shipping_id' }] },
                    });
                    const deepened = rows.some(row => row.owner_id && typeof row.owner_id === 'object');
                    const apple = await g.sys.cache.getKey('Apple');
                    const samsung = await g.sys.cache.getKey('Samsung');
                    return { deepened, apple: apple ?? null, samsung: samsung ?? null };
                };
                module.exports = main;`,
        };
    }

    6002() { // 34_OTHERS_ALL_DB > (COMMON:25)
        return {
            description: 'Internal',
            image_url: 'https://loremflickr.com/640/480/fashion',
            price: 82459,
            category_id: 16188,
            owner_id: {
                first_name: 'Mortimer',
                last_name: 'Owen',
                phone: '9668099246',
                last_update: '2023-01-22T14:07:42.641Z',
                pincode: 72097,
                shipping_id: 863267894,
            },
            created_at: '2023-01-22T20:26:43.749Z',
            status: 205,
        };
    }

    6003() { // 34_OTHERS_ALL_DB  > (COMMON:18)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_DEL_DELETE_BY_ID',
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("MSI", "RAM");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("DELL", "SCREEN");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6004() { // 34_OTHERS_ALL_DB  > (COMMON:18)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_PUT_UPDATE_BY_ID',
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("PEN", "BLUE");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("PENCIL", "GREY");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6005() { // 2_GET_ALL  > (COMMON:113)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return {"preHook":g.shared.preHook, "postHook":g.req.auth};
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.shared.preHook = g.req.auth;
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6006() { // 2_GET_ALL > (COMMON:124)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            // language=JS
            instanceApiSettingCode: `import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: ['customers_token', 'aws_test_provider', 'google_test_provider', 'azure_test_provider'],
                }
                module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    6007() { // 19_CUSTOM_APIS > (COMMON:232, 244)
        const customAPI = <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'prePostHookAuth',
                    label: 'prePostHookAuth',
                    path: '/prePostHookAuth',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return g.req.auth;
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
                            return g.req.auth;
                        }
                        module.exports = main;
                    `,
                    apiCodeStrJS: '',
                    apiCodeStrMap: '',
                    isActive: false,
                    preHooks: [
                        {
                            name: 'pre1',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    g.shared.preHook = g.req.auth;
                                };
                                module.exports = main;
                            `,
                            _id: '63bfdf7b503bfd47ea9bad0d',
                        },
                    ],
                    postHooks: [
                        {
                            name: 'post1',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    let output = g.res.output;
                                    return {"preHook":g.shared.preHook, "postHook":g.req.auth, "output":output};
                                };
                                module.exports = main;
                            `,
                            _id: '63bfdf7b503bfd47ea9bad0d',
                        },
                    ],
                },
            ],
        };
        const authTokenInfo = `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'prePostHookAuth',
                    label: 'prePostHookAuth',
                    path: '/prePostHookAuth',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: ['customers_token', 'aws_test_provider', 'google_test_provider', 'azure_test_provider'],
                };module.exports = customApi;`;
        return {
            customAPI,
            authTokenInfo,
        };
    }

    6008() { // 20_SYSTEM_APIS  > (COMMON:124)
        return {
            apiId: 'ENCRYPT_DATA',
            active: true,
            user: ST.g.adminUser._id,
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return {"preHook":g.shared.preHook, "postHook":g.req.auth};
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.shared.preHook = g.req.auth;
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6014() { // 19_CUSTOM_APIS > (COMMON:251)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'getTokenFromEncryptedString',
                    label: 'getTokenFromEncryptedString',
                    path: '/getTokenFromEncryptedString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    const decryptData = await g.sys.system.decrypt(g.req.body);
                    return await g.sys.system.getToken({
                        name: 'customers_token',
                        u: decryptData.e,
                        p: decryptData.p,
                    });
                }
                module.exports = main;
            `,
        };
    }

    6015() { // 34_OTHERS_ALL_DB > (COMMON:35)
        return {
            user_name: 'SAVA',
            password: 'U2FsdGVkX19YRAI00JaRWRuQ6tTAcvzUCrwbsl+uJ54=',
        };
    }

    6016() { // 19_CUSTOM_APIS > (COMMON:253)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'getSecretTest',
                    label: 'getSecretTest',
                    path: '/getSecretTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.system.getSecret("common.productInsertionFee");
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
                            return await g.sys.system.getSecret("common.productInsertionFee");;
                        }
                        module.exports = main;
                    `,
                    apiCodeStrJS: '',
                    apiCodeStrMap: '',
                    isActive: false,
                    preHooks: [
                        {
                            name: 'pre1',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    g.shared.preHook = await g.sys.system.getSecret("amAndAMDBAuthTokenInfo[0]");
                                };
                                module.exports = main;
                            `,
                            _id: '63bfdf7b503bfd47ea9bad0d',
                        },
                    ],
                    postHooks: [
                        {
                            name: 'post1',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return {
                                        "preHook":g.shared.preHook,
                                        "postHook":await g.sys.system.getSecret("common.encryptionAlgorithm"),
                                        "output": g.res.output,
                                        "other": await g.sys.system.getSecret("common.Bhavesh")
                                    };
                                };
                                module.exports = main;
                            `,
                            _id: '63bfdf7b503bfd47ea9bad0d',
                        },
                    ],
                },
            ],
        };
    }

    6017() { // 2_GET_ALL  > (COMMON:145)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return {
                                "preHook":g.shared.preHook,
                                "postHook":await g.sys.system.getSecret("common.encryptionAlgorithm"),
                                "output": g.res.output,
                                "other": await g.sys.system.getSecret("common.Bhavesh")
                            };
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.shared.preHook = await g.sys.system.getSecret("amAndAMDBAuthTokenInfo[0]");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6018() { // 20_SYSTEM_APIS  > (COMMON:141)
        return {
            apiId: 'ENCRYPT_DATA',
            active: true,
            user: ST.g.adminUser._id,
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return {
                                "preHook":g.shared.preHook,
                                "postHook":await g.sys.system.getSecret("common.encryptionAlgorithm"),
                                "output": g.res.output,
                                "other": await g.sys.system.getSecret("common.Bhavesh")
                            };
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.shared.preHook = await g.sys.system.getSecret("amAndAMDBAuthTokenInfo[0]");
                        };
                        module.exports = main;
                    `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    6020() { // 41_GIT_TESTS > (TICKET_582:1)
        return {
            type: 'MONGO_DB',
            name: 'mongodb1',
            label: 'mongodb1',
            connectionString: 'connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10000,
            user: ST.g.adminUserJohn._id,
        };
    }

    6021() { // 41_GIT_TESTS  > (TICKET_582:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customApiSample',
                    label: 'customApiSample',
                    path: '/customApiSample',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: "world" };
                }
                module.exports = main;
            `,
        };
    }

    6022() { // 19_CUSTOM_APIS  > (COMMON:255)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'automaticCacheReset',
                    label: 'automaticCacheReset',
                    path: '/automaticCacheReset',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                    resetCacheOnModificationOf: ['DB:mongodb:inventory:customers', 'CA:sleepTime', 'TP:decimal:1.0.0']
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: "world" };
                }
                module.exports = main;
            `,
        };
    }

    6023() { // 19_CUSTOM_APIS  > (COMMON:261)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveNewDataCustomApi',
                    label: 'saveNewDataCustomApi',
                    path: '/saveNewDataCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.db.saveSingleOrMultiple({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "customers",
                        saveData: {
                            "customer_id": 8952,
                            "first_name": "JODI",
                            "last_name": "Jodie",
                            "phone": 324925745348,
                            "last_update": "2021-09-23T06:39:45.000Z",
                            "pincode": 47285,
                            "shipping_id": 2222
                        }
                    });
                }
                module.exports = main;
            `,
        };
    }

    6025() { // 27_OTHERS > (COMMON:121)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_POST_BULK_INSERT',
            // language=JS
            instanceApiSettingCode: `import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypesForAPI = {
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    acceptOnlyEncryptedData: true
                }
                module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    6026() { // 27_OTHERS  > (COMMON:145)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'acceptOnlyEncryptedDataTest',
                    label: 'acceptOnlyEncryptedDataTest',
                    path: '/acceptOnlyEncryptedDataTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                    acceptOnlyEncryptedData: true
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let body = g.req.body;
                    let queryParam = g.req.query;
                    return {body,queryParam};
                }
                module.exports = main;
            `,
        };
    }

    6027() { // 27_OTHERS > (COMMON:149)
        return {
            apiId: 'ENCRYPT_DATA',
            sysApiSettingCode: `
                import * as T from 'types';
                let systemApi: T.ISystemApiSettingsTypes = {
                    enableCaching: false,
                    acceptOnlyEncryptedData: true,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = systemApi;
            `,
            user: ST.g.adminUser._id,
        };
    }

    6029() { // 19_CUSTOM_APIS  > (COMMON:302)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'circularDependencyTest',
                    label: 'circularDependencyTest',
                    path: '/circularDependencyTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "products",
                        skipHookRunning: false
                    });
                }
                module.exports = main;
            `,
        };
    }

    6030() { // 19_CUSTOM_APIS  > (COMMON:305)
        return {
            name: 'eventForCircularDependency',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            triggerOnApis: [],
            eventListeners: [
                {
                    name: 'ls1_eventForCircularDependency',
                    eventListenerTimeoutInMinutes: 50,
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return await g.sys.system.emitEvent("eventForCircularDependency");
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: '',
                    apiCodeStrMap: '',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return await g.sys.system.emitEvent("eventForCircularDependency");
                                };
                                module.exports = main;
                            `,
                            apiCodeStrJS: '',
                            apiCodeStrMap: '',
                            isActive: true,
                            _id: '63804aa326a14100daa1de81',
                        },
                    ],
                    _id: '63804aa326a14100daa1de80',
                    id: 2,
                },
            ],
        };
    }

    6031() { // 19_CUSTOM_APIS  > (COMMON:306)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'eventCircularDependencyTest',
                    label: 'eventCircularDependencyTest',
                    path: '/eventCircularDependencyTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.system.emitEvent("eventForCircularDependency");
                }
                module.exports = main;
            `,
        };
    }

    6032() { // 19_CUSTOM_APIS  > (COMMON:308)
        return {
            name: 'entForCircularDependencyInstance',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            triggerOnApis: [],
            eventListeners: [
                {
                    name: 'ls1_eventForCircularDependency',
                    eventListenerTimeoutInMinutes: 50,
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return await g.sys.db.getAll({
                                instance: "mongodb",
                                database: "inventory",
                                collection: "products",
                                skipHookRunning: false
                            });
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: '',
                    apiCodeStrMap: '',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return await g.sys.db.getAll({
                                        instance: "mongodb",
                                        database: "inventory",
                                        collection: "products",
                                        skipHookRunning: false
                                    });
                                };
                                module.exports = main;
                            `,
                            apiCodeStrJS: '',
                            apiCodeStrMap: '',
                            isActive: true,
                            _id: '63804aa326a14100daa1de81',
                        },
                    ],
                    _id: '63804aa326a14100daa1de80',
                    id: 2,
                },
            ],
        };
    }

    6033() { // 19_CUSTOM_APIS  > (COMMON:310)
        return [
            {
                name: 'pre1',
                isActive: true,
                hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return await g.sys.system.emitEvent("eventForCircularDependency");
                        };
                        module.exports = main;
                        `,
                _id: '63bfdf7b503bfd47ea9bad0d',
            },
        ];
    }

    6034() { // 19_CUSTOM_APIS  > (COMMON:306)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'eCDT',
                    label: 'eCDT',
                    path: '/eCDT',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.system.emitEvent("entForCircularDependencyInstance");
                }
                module.exports = main;
            `,
        };
    }

    6035() { // 19_CUSTOM_APIS  > (COMMON:313)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'eICDT',
                    label: 'eICDT',
                    path: '/eICDT',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let ev = g.sys.system.emitEvent("eventForCircularDependency");
                    let ins = g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "products"
                    });
                    return {ev, ins};
                }
                module.exports = main;
            `,
        };
    }

    6036() { // 19_CUSTOM_APIS  > (COMMON:313)
        return {
            name: 'all_permission_cd',
            user: '',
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
                allEvents: true,
                allSchedulers: false,
            },
            queryParams: {
                instanceNames: [],
                databaseNames: [],
                collectionNames: [],
                supportedApiNames: [],
                customApiNames: [],
                systemApiNames: [],
                eventNames: [],
                schedulersNames: [],
            },
        };
    }

    6037() { // 19_CUSTOM_APIS  > (COMMON:319)
        return {
            apiId: 'GET_TOKEN',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.db.getAll({
                                instance: "mongodb",
                                database: "inventory",
                                collection: "products",
                                skipHookRunning: false
                            });
                        };
                        module.exports = main;
                    `,
                    _id: '63e217daf3396fa5e2ac3e0e',
                },
            ],
            user: '',
            active: true,
            postHooks: [],
        };
    }

    6038() { // 19_CUSTOM_APIS  > (COMMON:323)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'forLoopMultipleCall',
                    label: 'forLoopMultipleCall',
                    path: '/forLoopMultipleCall',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let arr = [];
                    for (let i=1; i<=20; i++) {
                        let res = await g.sys.db.getAll({
                            instance: "mongodb",
                            database: "inventory",
                            collection: "customers",
                            queryParams: {
                                limit: 1
                            }
                        });
                        arr.push(res);
                    }
                    return arr;
                }
                module.exports = main;
            `,
        };
    }

    6039() { // 41_GIT_TESTS > (TICKET_584:11)
        return {
            instance: '',
            databaseName: 'danny_db',
            collectionName: 'danny_col',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    6041() { // 41_GIT_TESTS > (COMMON:30, TICKET_584:9)
        return {
            properties: {},
            instance: '',
            collectionName: 'danny_col',
            databaseName: 'danny_db',
            propertiesCode: "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n\nlet schema: ISchemaType = {\n    \"id\": EType.string\n};\n\nlet validations: T.IDataValidation[] = [\n];\n\nmodule.exports = { schema, validations };",
            user: ST.g.devAccountDanny._id,
        };
    }

    6044() { // 41_GIT_TESTS  > (TICKET_584:81)
        return <ICustomApi_P>{
            apiDocs: 'API Documentation',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'gitRevertFeature',
                    label: 'gitRevertFeature',
                    path: '/gitRevertFeature',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: "world" };
                }
                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    preHooks: [
                        {
                            name: 'pre_1',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world1' };\n};\nmodule.exports = main;",
                            _id: '6380a3ad35aef888e9e2da38',
                        },
                        {
                            name: 'pre_2',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world2' };\n};\nmodule.exports = main;",
                            _id: '6380a3b5c3c02629d49a7ad2',
                        },
                    ],
                    postHooks: [
                        {
                            name: 'post_1',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world3' };\n};\nmodule.exports = main;",
                            _id: '6380a3bc4f9b624bd5582c64',
                        },
                        {
                            name: 'post_2',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world4' };\n};\nmodule.exports = main;",
                            _id: '6380a3c4d0dfade92bbd6d14',
                        },
                    ],
                },
            ],
        };
    }

    6048() { // 41_GIT_TESTS > (TICKET_584:129)
        return {
            name: 'Git_Revert_Feature',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: "class Utility_1 {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utility_1();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: 'class Bkk {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        return x * y;\n    }\n\n}\n\nlet temp = new Bkk();\nexport = temp;',
                    apiCodeStrJS: '"use strict";\r\nclass Bkk {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        return x * y;\r\n    }\r\n}\r\nlet temp = new Bkk();\r\nmodule.exports = temp;',
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";AAAA,MAAM,GAAG;IAEL,GAAG,CAAC,CAAS,EAAE,CAAS;QACpB,OAAO,CAAC,GAAG,CAAC,CAAC;IACjB,CAAC;IAED,KAAK,CAAC,CAAS,EAAE,CAAS;QACtB,OAAO,CAAC,GAAG,CAAC,CAAC;IACjB,CAAC;CAEJ;AAED,IAAI,IAAI,GAAG,IAAI,GAAG,EAAE,CAAC;AACrB,iBAAS,IAAI,CAAC"}',
                    isActive: false,
                    _id: '63e5de2c7ba26ef33b63bcaa',
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: 'class Bkk {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        return x + y;\n    }\n\n}\n\nlet temp = new Bkk();\nexport = temp;',
                },
                {
                    name: '2.0.0',
                    version: '2.0.0',
                    isActive: true,
                    apiCodeStr: 'class Bkk {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        return x - y;\n    }\n\n}\n\nlet temp = new Bkk();\nexport = temp;',
                },
            ],
        };
    }

    6050() { // 19_CUSTOM_APIS  > (TICKET_584:144)
        return {
            name: 'eventForGitRevertFeature',
            isAutomaticallyTriggerOnApiHit: true,
            user: '',
            triggerOnApis: [
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'HASH_DATA',
                },
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'CALL_EXTERNAL_API',
                },
            ],
            eventListeners: [
                {
                    name: 'lt1',
                    eventListenerTimeoutInMinutes: 2,
                    apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world1' };\n};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world2' };\n};\nmodule.exports = main;",
                            apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                            apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                            isActive: true,
                            _id: '63e60ed07ba26ef33b63e010',
                        },
                    ],
                    _id: '63e60ed07ba26ef33b63e00f',
                },
                {
                    name: 'lt2',
                    eventListenerTimeoutInMinutes: 12,
                    apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world3' };\n};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world4' };\n};\nmodule.exports = main;",
                            apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                            apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                            isActive: false,
                            _id: '63e60ed77ba26ef33b63e01d',
                        },
                        {
                            name: '1.0.0',
                            version: '1.0.0',
                            isActive: true,
                            apiCodeStr: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world5' };\n};\nmodule.exports = main;",
                        },
                    ],
                    _id: '63e60ed77ba26ef33b63e01c',
                },
            ],
        };
    }

    6054() { // 41_GIT_TESTS > (TICKET_584:215)
        return {
            settings: {
                sandbox: {
                    sandboxCount: 4,
                    dependencies: {
                        nodeJS: [
                            {
                                name: 'bhai',
                                version: '1.0.5',
                                active: true,
                                rowId: '1',
                            },
                        ],
                    },
                },
                allowedOrigins: ['http://localhost:4626'],
                dockerFile: `
FROM node:22.17.0-alpine3.22
WORKDIR /usr/src/app

RUN npm install -g pnpm@10.27.0
RUN apk add --update --no-cache build-base g++ make libc6-compat gcompat python3

# install custom packages here like below
# RUN apk add g++ make python3

ARG A_DOCKERFILE_HASH
ENV A_DOCKERFILE_HASH=$\{A_DOCKERFILE_HASH\}

ARG A_PACKAGE_JSON_HASH
ENV A_PACKAGE_JSON_HASH=$\{A_PACKAGE_JSON_HASH\}
COPY ./package.json ./
RUN pnpm install

ARG A_CODE_HASH
ENV A_CODE_HASH=$\{A_CODE_HASH\}

ARG NODE_OPTIONS
ENV NODE_OPTIONS=$\{NODE_OPTIONS\}

COPY . .

# So, if we add new package, we won't have to build above base things.
ARG A_NEW_PACKAGES_INSTALL_CMD
ENV A_NEW_PACKAGES_INSTALL_CMD=$\{A_NEW_PACKAGES_INSTALL_CMD\}
RUN $A_NEW_PACKAGES_INSTALL_CMD

EXPOSE 4631
EXPOSE 4632
EXPOSE 9229
CMD [ "npm", "run", "start" ]

                `,
            },
        };
    }

    6061() { // 34_OTHERS_ALL_DB > (COMMON:38)
        return [
            {
                name: 'customers',
                instanceId: '',
                instanceName: '',
                databaseName: 'inventory',
                _id: '-1965956218',
                schemaIsGenerated: true,
                collectionSettingIsCreated: false,
                isChangeHappenedInTable: false,
            },
        ];
    }

    6062() { // 20_SYSTEM_APIS  > (COMMON:150)
        return <ICustomApi_P>{
            apiDocs: 'API Documentation',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'manuallyGivenAlgo',
                    label: 'manuallyGivenAlgo',
                    path: '/manuallyGivenAlgo',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let enc = await g.sys.system.encrypt("Bhavesh", T.EEncryptionAlgorithm.RC4, 'bk');
                    return await g.sys.system.decrypt(enc, T.EEncryptionAlgorithm.RC4, 'bk');
                }
                module.exports = main;
            `,
        };
    }

    6063() { // 20_SYSTEM_APIS  > (COMMON:152)
        return <ICustomApi_P>{
            apiDocs: 'API Documentation',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'manuallyWrongGivenAlgo',
                    label: 'manuallyWrongGivenAlgo',
                    path: '/manuallyWrongGivenAlgo',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let enc = await g.sys.system.encrypt("Bhavesh", "ABCD", 'bk');
                    return await g.sys.system.decrypt(enc, "ABCD", 'bk');
                }
                module.exports = main;
            `,
        };
    }

    6064() { // 20_SYSTEM_APIS  > (COMMON:154)
        return <ICustomApi_P>{
            apiDocs: 'API Documentation',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'differentAlgo',
                    label: 'differentAlgo',
                    path: '/differentAlgo',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let enc = await g.sys.system.encrypt("Bhavesh", T.EEncryptionAlgorithm.RC4, 'bk');
                    return await g.sys.system.decrypt(enc, T.EEncryptionAlgorithm.AES, 'bk');
                }
                module.exports = main;
            `,
        };
    }

    6065() { // 20_SYSTEM_APIS  > (COMMON:156)
        return <ICustomApi_P>{
            apiDocs: 'API Documentation',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'differentKey',
                    label: 'differentKey',
                    path: '/differentKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let enc = await g.sys.system.encrypt("Bhavesh", T.EEncryptionAlgorithm.RC4, 'bk');
                    return await g.sys.system.decrypt(enc, T.EEncryptionAlgorithm.RC4, 'bkk');
                }
                module.exports = main;
            `,
        };
    }

    6066() { // 27_OTHERS > (COMMON:157)
        return {
            instanceName: ST.g.instances.mysql_8.name,
            databaseName: 'inventory',
            collectionName: 'orders',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: true,
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    6067() { // 27_OTHERS > (COMMON:165)
        return {
            id: 989898,
            name: 'Mariam23',
            description: 'MM',
            image_url: '',
            price: 42187,
            category_id: 56572,
            owner_id: 3,
            created_at: '2021-02-03T21:07:00.000Z',
            status: 0,
        };
    }

    6068() { // 20_SYSTEM_APIS > (COMMON:130)
        return {
            user: '608ea15e890e0c4d20101a4d',
            sysApiSettingCode: "import * as T from 'types';\n\nlet systemApi: T.ISystemApiSettingsTypes = {\n    enableCaching: false, // need to provide external redis settings from root user.\n    acceptOnlyEncryptedData: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    \n    // No value = pickup authProviders from default secret \n    // Empty Array = Only AM authorization required because we are overriding default secret's authProviders\n    // authProviders: [],\n\n};\nmodule.exports = systemApi;",
            apiId: 'ENCRYPT_DATA',
        };
    }

    6001() { // 34_OTHERS_ALL_DB > (COMMON:22)
        return {
            customer_id: 6969,
            first_name: 'MB',
            last_name: 'Kadiya',
            phone: 937985417051,
            last_update: '2022-11-09T14:39:52.000Z',
            pincode: 69089,
            shipping_id: 88,
        };
    }
}

const temp = new Body6();
export default temp;
