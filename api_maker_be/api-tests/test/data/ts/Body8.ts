import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';
import { EBackendType } from '../../../src/app/enums/shared/EBackendType';

class Body8 {
    8000() { // 43_TICKET_726 > (INSTANCE_API:44)
        return {
            type: 'MONGO_DB',
            name: 'mongo_alias',
            connectionString: 'common.connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10000,
            user: `${ST.g.adminUser._id}`,
        };
    }

    8001() { // 43_TICKET_726  > (INSTANCE_API:46)
        return {
            name: 'renameInstance',
            user: `${ST.g.adminUser._id}`,
            active: true,
            fields: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allFields: false,
                allCustomApis: false,
                allSystemApis: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                instanceNames: [
                    'mongo_alias',
                ],
                databaseNames: [
                    'mongo_alias:inventory',
                ],
                collectionNames: [
                    'mongo_alias:inventory:customers',
                ],
                supportedApiNames: [
                    'mongo_alias:inventory:customers:SCHEMA_GET_ALL',
                ],
                fields: [
                    'mongo_alias:inventory:customers:customer_id',
                ],
            },
        };
    }

    8003() { // 43_TICKET_726  > (COMMON:86)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {
                ticket726: {
                    saveResponseInLog: true,
                },
            },
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {
                'Instance APIs:mongo_alias:inventory:customers:Get all - schema': {
                    saveResponseInLog: true,
                },
                'Custom APIs:ticket726': {
                    saveResponseInLog: true,
                },
            },
            apisRegex: {},
            queryParams: {
                customApiNames: [
                    'ticket726',
                ],
                webSocketEventNames: [
                    'Instance APIs:mongo_alias:inventory:customers:Get all - schema',
                    'Custom APIs:ticket726',
                ],
            },
        };
    }

    8005() { // 34_OTHERS_ALL_DB  > (COMMON:41)
        return [
            {
                customer_id: 519,
                first_name: 'Cedrick',
                last_name: 'Lazaro',
                last_update: '2023-07-25T04:50:01.223Z',
                phone: '9866751244',
                pincode: 71879,
                shipping_id: 422892769,
            },
            {
                customer_id: 520,
                first_name: 'Osborne',
                last_name: 'Lucile',
                last_update: '2023-07-24T18:48:20.511Z',
                phone: '123456789',
                pincode: 14636,
                shipping_id: 212794414,
            },
            {
                customer_id: 521,
                first_name: 'Osborne',
                last_name: 'Lucile',
                last_update: '2023-07-24T18:48:20.511Z',
                phone: '9123456789',
                pincode: 14636,
                shipping_id: 212794414,
            },
        ];
    }

    8006() { // 19_CUSTOM_APIS  > (COMMON:359)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'preHookReturnTest',
                    label: 'preHookReturnTest',
                    path: '/preHookReturnTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                };
                module.exports = main;`,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {    \n};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\nObject.defineProperty(exports, \"__esModule\", { value: true });\nasync function main(g) {\n    // Place your API code here.\n    return { hello: 'world' };\n}\n;\nmodule.exports = main;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    preHooks: [
                        {
                            name: 'asdf',
                            isActive: true,
                            hookCode: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';
                                async function main(g: T.IAMGlobal) {
                                    g.res.output = 'Return value';
                                };
                                module.exports = main;`,
                            _id: '64d0b51893e97a51c93cc66b',
                        },
                    ],
                    postHooks: [],
                    _id: '64d0b4a04cc0c3fd9aeb4697',
                },
            ],
        };
    }

    8007() { // 41_GIT_TESTS > (TICKET_584:197)
        return {
            name: 'db_migration',
            order: 3232,
            label: 'db_migration',
            dbMigrationTimeoutInMinutes: 123,
            isScriptExecutedCalculated: true,
            user: '',
            dbMigrationScriptCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { name: 'Bhavesh Kadiya' };
                };
                module.exports = main;`,
        };
    }

    8008() { // 2_GET_ALL > (COMMON:158)
        return {
            find: {
                first_name: { $in: ['ED', 'MATTHEW'] },
            },
            updateData: {
                last_update: '2023-08-31T04:13:59.293Z',
            },
        };
    }

    8009() { // 2_GET_ALL > (COMMON:159)
        return {
            find: {
                last_update: { $gt: '2023-02-05T22:05:19.475Z' },
            },
            getTotalCount: true,
        };
    }

    8010() { // 19_CUSTOM_APIS  > (COMMON:361)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return "API Maker"
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    8011() { // 19_CUSTOM_APIS  > (COMMON:362)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'skipHookRunningTest',
                    label: 'skipHookRunningTest',
                    path: '/skipHookRunningTest',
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
                        skipHookRunning: true
                    });
                }
                module.exports = main;
            `,
        };
    }

    8012() { // 19_CUSTOM_APIS  > (COMMON:364)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return "API Maker"
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [],
        };
    }

    8013() { // 19_CUSTOM_APIS  > (COMMON:366)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return "API Maker"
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
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return "API Maker"
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    8014() { // 19_CUSTOM_APIS  > (COMMON:369)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            console.log(g.req.auth);
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    8015() { // 19_CUSTOM_APIS  > (COMMON:373)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [
                {
                    name: 'pre1',
                    runOnNativeProcess: true,
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return 'API Maker';
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    8016() { // 19_CUSTOM_APIS  > (COMMON:378)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'nativeRunTest',
                    label: 'nativeRunTest',
                    path: '/nativeRunTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                    runOnNativeProcess: true,
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "products",
                        skipHookRunning: true
                    });
                }
                module.exports = main;
            `,
        };
    }

    8017() { // 23_ALL_EVENTS  > (COMMON:63)
        return {
            name: 'nativeRun',
            eventListenerTimeoutInMinutes: 100,
            apiCodeStr: '',
            isAutomaticallyTriggerOnApiHit: true,
            triggerOnApis: [
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'ENCRYPT_DATA',
                    _id: '652f89973dcff37bbd1f5fe4',
                },
            ],
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'el1',
                    eventListenerTimeoutInMinutes: 100,
                    runOnNativeProcess: true,
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("nativeKey1",'000');
                        };
                        module.exports = main;
                    `,
                    id: 1,
                },
                {
                    name: 'el2',
                    eventListenerTimeoutInMinutes: 100,
                    runOnNativeProcess: false,
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            await g.sys.cache.setKey("nativeKey2",'111');
                        };
                        module.exports = main;
                    `,
                    id: 2,
                },
            ],
            __v: 0,
        };
    }

    8018() { // 23_ALL_EVENTS  > (COMMON:63)
        return {
            name: 'cycleErrorEvent',
            isAutomaticallyTriggerOnApiHit: true,
            triggerOnApis: [
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'ENCRYPT_DATA',
                    _id: '652f89973dcff37bbd1f5fe4',
                },
            ],
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'ev1',
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            for (let i = 0; i < 100; i++) {
                                g.sys.db.getAll({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    noCycle: true,
                                    skipHookRunning: true
                                }).then((item) => {
                                    console.log(item.length);
                                }).catch(err => {
                                    console.log(err);
                                })
                            }
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: '"use strict";\nObject.defineProperty(exports, "__esModule", { value: true });\nasync function main(g) {\n    for (let i = 0; i < 100; i++) {\n        g.sys.db.getAll({\n            instance: "mongodb",\n            database: "admin_inventory",\n            collection: "customers",\n            noCycle: true,\n            skipHookRunning: true\n        }).then((item) => {\n            console.log(item);\n        }).catch(err => {\n            console.log(err);\n        });\n    }\n}\n;\nmodule.exports = main;',
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AACA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,KAAK,IAAI,CAAC,GAAG,CAAC,EAAE,CAAC,GAAG,GAAG,EAAE,CAAC,EAAE,EAAE;QAC1B,CAAC,CAAC,GAAG,CAAC,EAAE,CAAC,MAAM,CAAC;YACZ,QAAQ,EAAE,SAAS;YACnB,QAAQ,EAAE,iBAAiB;YAC3B,UAAU,EAAE,WAAW;YACvB,OAAO,EAAE,IAAI;YACb,eAAe,EAAE,IAAI;SACxB,CAAC,CAAC,IAAI,CAAC,CAAC,IAAI,EAAE,EAAE;YACb,OAAO,CAAC,GAAG,CAAC,IAAI,CAAC,CAAC;QACtB,CAAC,CAAC,CAAC,KAAK,CAAC,GAAG,CAAC,EAAE;YACX,OAAO,CAAC,GAAG,CAAC,GAAG,CAAC,CAAC;QACrB,CAAC,CAAC,CAAA;KACL;AACL,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    for (let i = 0; i < 100; i++) {
                                        g.sys.db.getAll({
                                            instance: "mongodb",
                                            database: "inventory",
                                            collection: "customers",
                                            noCycle: true,
                                            skipHookRunning: true
                                        }).then((item) => {
                                            console.log(item.length);
                                        }).catch(err => {
                                            console.log(err);
                                        })
                                    }
                                };
                                module.exports = main;
                            `,
                            apiCodeStrJS: '"use strict";\nObject.defineProperty(exports, "__esModule", { value: true });\nasync function main(g) {\n    for (let i = 0; i < 100; i++) {\n        g.sys.db.getAll({\n            instance: "mongodb",\n            database: "admin_inventory",\n            collection: "customers",\n            noCycle: true\n        })\n            .then((item) => {\n            console.log(item);\n        })\n            .catch(err => {\n            console.log(err);\n        });\n    }\n}\n;\nmodule.exports = main;',
                            apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,KAAK,IAAI,CAAC,GAAG,CAAC,EAAE,CAAC,GAAG,GAAG,EAAE,CAAC,EAAE,EAAE;QAC1B,CAAC,CAAC,GAAG,CAAC,EAAE,CAAC,MAAM,CAAC;YACZ,QAAQ,EAAE,SAAS;YACnB,QAAQ,EAAE,iBAAiB;YAC3B,UAAU,EAAE,WAAW;YACvB,OAAO,EAAE,IAAI;SAChB,CAAC;aACG,IAAI,CAAC,CAAC,IAAI,EAAE,EAAE;YACX,OAAO,CAAC,GAAG,CAAC,IAAI,CAAC,CAAC;QACtB,CAAC,CAAC;aACD,KAAK,CAAC,GAAG,CAAC,EAAE;YACT,OAAO,CAAC,GAAG,CAAC,GAAG,CAAC,CAAC;QACrB,CAAC,CAAC,CAAA;KACT;AACL,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                            isActive: true,
                            _id: '652fb5aa4e2215ee99b56194',
                        },
                    ],
                    runOnNativeProcess: false,
                },
            ],
            __v: 0,
        };
    }

    8019() { // 23_ALL_EVENTS  > (COMMON:73)
        return {
            name: 'cycleErrorEvent',
            isAutomaticallyTriggerOnApiHit: true,
            triggerOnApis: [
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'ENCRYPT_DATA',
                    _id: '652f89973dcff37bbd1f5fe4',
                },
            ],
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'ev1',
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            for (let i = 0; i < 100; i++) {
                                g.sys.db.getAll({
                                    instance: "mongodb",
                                    database: "inventory",
                                    collection: "customers",
                                    noCycle: false,
                                    skipHookRunning: true
                                }).then((item) => {
                                    console.log(item.length);
                                }).catch(err => {
                                    console.log(err);
                                })
                            }
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: '"use strict";\nObject.defineProperty(exports, "__esModule", { value: true });\nasync function main(g) {\n    for (let i = 0; i < 100; i++) {\n        g.sys.db.getAll({\n            instance: "mongodb",\n            database: "admin_inventory",\n            collection: "customers",\n            noCycle: true,\n            skipHookRunning: true\n        }).then((item) => {\n            console.log(item);\n        }).catch(err => {\n            console.log(err);\n        });\n    }\n}\n;\nmodule.exports = main;',
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AACA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,KAAK,IAAI,CAAC,GAAG,CAAC,EAAE,CAAC,GAAG,GAAG,EAAE,CAAC,EAAE,EAAE;QAC1B,CAAC,CAAC,GAAG,CAAC,EAAE,CAAC,MAAM,CAAC;YACZ,QAAQ,EAAE,SAAS;YACnB,QAAQ,EAAE,iBAAiB;YAC3B,UAAU,EAAE,WAAW;YACvB,OAAO,EAAE,IAAI;YACb,eAAe,EAAE,IAAI;SACxB,CAAC,CAAC,IAAI,CAAC,CAAC,IAAI,EAAE,EAAE;YACb,OAAO,CAAC,GAAG,CAAC,IAAI,CAAC,CAAC;QACtB,CAAC,CAAC,CAAC,KAAK,CAAC,GAAG,CAAC,EAAE;YACX,OAAO,CAAC,GAAG,CAAC,GAAG,CAAC,CAAC;QACrB,CAAC,CAAC,CAAA;KACL;AACL,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    for (let i = 0; i < 100; i++) {
                                        g.sys.db.getAll({
                                            instance: "mongodb",
                                            database: "inventory",
                                            collection: "customers",
                                            noCycle: false,
                                            skipHookRunning: true
                                        }).then((item) => {
                                            console.log(item.length);
                                        }).catch(err => {
                                            console.log(err);
                                        })
                                    }
                                };
                                module.exports = main;
                            `,
                            apiCodeStrJS: '"use strict";\nObject.defineProperty(exports, "__esModule", { value: true });\nasync function main(g) {\n    for (let i = 0; i < 100; i++) {\n        g.sys.db.getAll({\n            instance: "mongodb",\n            database: "admin_inventory",\n            collection: "customers",\n            noCycle: true\n        })\n            .then((item) => {\n            console.log(item);\n        })\n            .catch(err => {\n            console.log(err);\n        });\n    }\n}\n;\nmodule.exports = main;',
                            apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,KAAK,IAAI,CAAC,GAAG,CAAC,EAAE,CAAC,GAAG,GAAG,EAAE,CAAC,EAAE,EAAE;QAC1B,CAAC,CAAC,GAAG,CAAC,EAAE,CAAC,MAAM,CAAC;YACZ,QAAQ,EAAE,SAAS;YACnB,QAAQ,EAAE,iBAAiB;YAC3B,UAAU,EAAE,WAAW;YACvB,OAAO,EAAE,IAAI;SAChB,CAAC;aACG,IAAI,CAAC,CAAC,IAAI,EAAE,EAAE;YACX,OAAO,CAAC,GAAG,CAAC,IAAI,CAAC,CAAC;QACtB,CAAC,CAAC;aACD,KAAK,CAAC,GAAG,CAAC,EAAE;YACT,OAAO,CAAC,GAAG,CAAC,GAAG,CAAC,CAAC;QACrB,CAAC,CAAC,CAAA;KACT;AACL,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                            isActive: true,
                            _id: '652fb5aa4e2215ee99b56194',
                        },
                    ],
                    runOnNativeProcess: false,
                },
            ],
            __v: 0,
        };
    }

    8020() { // 44_VIRTUAL_FIELD  > (COMMON:1)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                },
                {
                    s_key: 'csc',
                },
            ],
        };
    }

    8021() { // 44_VIRTUAL_FIELD  > (COMMON:2)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                    isMultiple: true,
                },
                {
                    s_key: 'csc',
                    isMultiple: true,
                },
            ],
        };
    }

    8022() { // 44_VIRTUAL_FIELD  > (COMMON:5)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                },
                {
                    s_key: 'cp.csc',
                    isMultiple: true,
                },
            ],
        };
    }

    8023() { // 44_VIRTUAL_FIELD  > (COMMON:6)
        return [
            {
                id: 622,
                name: 'Mumbai',
                cp: {
                    id: 623,
                    name: 'Tinesh',
                    csc: {
                        id: 624,
                        name: 'Andheri',
                    },
                },
            },
            {
                id: 611,
                name: 'Banglore',
                cp: {
                    id: 612,
                    name: 'Nimesh',
                    csc: {
                        id: 613,
                        name: 'North',
                    },
                },
            },
        ];
    }

    8024() { // 44_VIRTUAL_FIELD  > (COMMON:7)
        return [
            {
                id: 622,
                name: 'Mumbai1',
                cp: {
                    id: 623,
                    name: 'Tinesh1',
                    csc: {
                        id: 624,
                        name: 'Andheri1',
                    },
                },
            },
            {
                id: 611,
                name: 'Banglore1',
                cp: {
                    id: 612,
                    name: 'Nimesh1',
                    csc: {
                        id: 613,
                        name: 'North1',
                    },
                },
            },
        ];
    }

    8025() { // 44_VIRTUAL_FIELD  > (COMMON:8)
        return {
            find: {},
            deep: [
                {
                    s_key: 'csc',
                },
            ],
        };
    }

    8026() { // 44_VIRTUAL_FIELD  > (COMMON:9)
        return {
            find: {},
            deep: [
                {
                    s_key: 'csc',
                    isMultiple: true,
                },
            ],
        };
    }

    8027() { // 44_VIRTUAL_FIELD  > (COMMON:10)
        return {
            find: {},
            deep: [
                {
                    s_key: 'branch_id',
                },
                {
                    s_key: 'cp_id',
                },
            ],
        };
    }

    8028() { // 44_VIRTUAL_FIELD  > (COMMON:11)
        return {
            find: {},
            deep: [
                {
                    s_key: 'branch_id',
                    isMultiple: true,
                },
                {
                    s_key: 'cp_id',
                    isMultiple: true,
                },
            ],
        };
    }

    8029() { // 44_VIRTUAL_FIELD  > (COMMON:12)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                    select: 'name',
                },
                {
                    s_key: 'csc',
                    select: 'name',
                },
            ],
        };
    }

    8030() { // 44_VIRTUAL_FIELD  > (COMMON:13)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                    select: 'branch_id, name',
                },
                {
                    s_key: 'csc',
                    select: 'branch_id, name',
                },
            ],
        };
    }

    8031() { // 44_VIRTUAL_FIELD  > (COMMON:14)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                    select: 'branch_id, name',
                    isMultiple: true,
                    limit: 1,
                },
                {
                    s_key: 'csc',
                    select: 'branch_id, name',
                    isMultiple: true,
                    limit: 1,
                },
            ],
        };
    }

    8032() { // 44_VIRTUAL_FIELD  > (COMMON:15)
        return {
            find: {},
            deep: [
                {
                    s_key: 'cp',
                    select: 'branch_id, name',
                    deep: [{
                        s_key: 'branch_id',
                        t_key: 'id',
                        t_col: 'branches',
                    }],
                },
                {
                    s_key: 'csc',
                    select: 'branch_id, name',
                    deep: [{
                        s_key: 'branch_id',
                        t_key: 'id',
                        t_col: 'branches',
                    }],
                },
            ],
        };
    }
}

const temp = new Body8();
export default temp;
