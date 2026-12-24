import * as mongodb from 'mongodb';
import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';
import { EBackendType } from '../../../src/app/enums/shared/EBackendType';
import DATABASES from '../../Utils/Databases';

class Body5 {
    5000() { // 27_OTHERS > (COMMON:107)
        return {
            name: 'tempUser',
            email: 'tempUser@admin.com',
            password: 'U2FsdGVkX1/mxl1CZlsZaq/esAzmzEaxKVVT9HprQno=',
            apiPath: 'tempUser',
            userType: 'ADMIN',
        };
    }

    5002() { // 34_OTHERS_ALL_DB > (COMMON:6)
        return {
            instance: '',
            database: 'inventory',
            collection: 'customers',
            data: {
                contact_email: 'jigar@example.com',
                customer_id: 1,
                last_name: 'GUINESS',
                phone: 123456000089,
                last_update: '2006-02-14T23:04:33.000Z',
                pincode: 100050,
                shipping_id: 'abc',
            },
        };
    }

    5003() { // 34_OTHERS_ALL_DB > (COMMON:7)
        return {
            instance: '',
            database: 'inventory',
            collection: 'customers',
            data: {
                customer_id: 1,
                last_name: 'G',
                phone: 123,
                last_update: '2006-02-14T23:04:33.000Z',
                pincode: 100,
                shipping_id: 9999999999,
                first_name: 'abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz',
            },
        };
    }

    5004() { // 34_OTHERS_ALL_DB > (COMMON:8)
        return {
            instance: '',
            database: 'inventory',
            collection: 'customers',
            data: {
                customer_id: 1,
                last_name: 'Gogi',
                phone: 123456789,
                last_update: '2006-02-14T23:04:33.000Z',
                pincode: 100452,
                shipping_id: 9999999,
                first_name: 'adsf',
            },
        };
    }

    5005() { // 37_AUTHORIZATION_TOKEN > (COMMON:49)
        return {
            instanceName: ST.g.instances.mongodb.name,
            databaseName: 'inventory',
            collectionName: 'orders',
            apiId: '__COLLECTION_SETTINGS__',
            // language=JS
            instanceApiSettingCode: `import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: ['customers_strs_token']
                }
                module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    5006() { // 37_AUTHORIZATION_TOKEN > (COMMON:53)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'overrideUserAuthorization',
                    label: 'overrideUserAuthorization',
                    path: '/overrideUserAuthorization',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "orders",
                    });
                }
                module.exports = main;
            `,
        };
    }

    5007() { // 20_SYSTEM_APIS > (COMMON:146) // this change of secret is temporary, once related test cases are completed it will revert.
        const keysCode = `
            import * as T from 'types';
            declare let module: any;
            let Secret: T.ISecretType = {
                common: {
                    productInsertionFee: 10,
                    encryptionAlgorithm: "AES",
                    secret: 'password',
                    nonce: 'my-nonce',
                    hashingAlgorithm: 'SHA256',
                    apiUserPasswords: {
                        default: '12345',
                    },
                },
                connectionString: {
                    mongodb: '${DATABASES.mongodb}',
                    mysql_8: '${DATABASES.mysql_8}',
                    mysql_5: 'mysql://root:root@127.0.0.1/sakila',
                    mariadb: '${DATABASES.mariadb}',
                    postgresql: '${DATABASES.postgresql}',
                }
            };
            module.exports = Secret;
        `;
        return ST.ML.m.TestUtils.getEncryptedStringJwtSecret(keysCode, EBackendType.AM);
    }

    5008() { // 37_AUTHORIZATION_TOKEN > (COMMON:50)
        return {
            name: 'customers_token',
            u: 'JENNIFER',
            p: 'DAVIS',
        };
    }

    5009() { // 37_AUTHORIZATION_TOKEN > (COMMON:51)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'overrideUserAuthorizationWithWrongCollection',
                    label: 'overrideUserAuthorizationWithWrongCollection',
                    path: '/overrideUserAuthorizationWithWrongCollection',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let ttoken = await g.sys.system.getToken({
                        name: 'customers_token',
                        u: 'Tom',
                        p: 'Cruise',
                    });
                    return await g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "orders",
                        headers: {'x-am-user-authorization': ttoken?.token || ""}
                    });
                }
                module.exports = main;
            `,
        };
    }

    5010() { // 37_AUTHORIZATION_TOKEN > (COMMON:55)
        return [
            {
                name: 'customers_token',
                u: 'JENNIFER',
                p: 'DAVIS',
            },
            {
                name: 'customers_token',
                u: 'JENNIFER',
                p: 'DAVIS',
            },
        ];
    }

    5011() { // 27_OTHERS > (VALIDATEDATA:59)
        return <ICustomApi_P>{
            apiDocs: '',
            // language=JavaScript
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                    label: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                    path: '/reqBodySchemaAndReqQueryParametersSchemaValidations',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    reqBodySchema: {
                        name: {
                            __type: T.EType.string,
                            validations: {
                                required: true
                            }
                        }
                    },
                    reqQueryParametersSchema: {
                        q1: {
                            __type: T.EType.number,
                            validations: {
                                required: true,
                                min: 5,
                                max: 999
                            }
                        }
                    }
                }
                module.exports = customApi;`,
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

    5012() { // 27_OTHERS > (VALIDATEDATA:68)
        return [
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    q1: 123,
                },
                type: 'BODY',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    name: [],
                },
                type: 'BODY',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    name: 'Hello',
                },
                type: 'QUERY_PARAMS',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    q1: 'Hello',
                },
                type: 'QUERY_PARAMS',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    q1: 0,
                },
                type: 'QUERY_PARAMS',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    q1: 1000,
                },
                type: 'QUERY_PARAMS',
            },
        ];
    }

    5013() { // 27_OTHERS > (VALIDATEDATA:69)
        return [
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    name: 'Bhavesh',
                },
                type: 'BODY',
            },
            {
                name: 'reqBodySchemaAndReqQueryParametersSchemaValidations',
                data: {
                    q1: 12,
                },
                type: 'QUERY_PARAMS',
            },
        ];
    }

    5016() { // 37_AUTHORIZATION_TOKEN > (COMMON:58)
        return [
            {
                u: 'testApiUser',
                p: '12345',
            },
            {
                name: 'customers_token',
                u: 'JENNIFER',
                p: 'DAVIS',
            },
        ];
    }

    5017() { // 37_AUTHORIZATION_TOKEN > (COMMON:59)
        return [
            {
                refresh_token: '',
            },
            {
                name: 'customers_token',
                refresh_token: '',
            },
        ];
    }

    5018() { // 37_AUTHORIZATION_TOKEN > (COMMON:60,61)
        return {};
    }

    5019() { // 37_AUTHORIZATION_TOKEN > (COMMON:64, 66)
        return {
            name: 'TestApiUser',
            user: '',
            username: 'testApiUser',
        };
    }

    5020() { // 37_AUTHORIZATION_TOKEN > (COMMON:67)
        return {
            name: 'customers_token',
            refresh_token: '',
        };
    }

    5021() { // 37_AUTHORIZATION_TOKEN > (COMMON:68)
        return {
            find: {
                first_name: 'JENNIFER',
                last_name: 'DAVIS',
            },
            updateData: {
                last_name: 'DAVIS2',
            },
        };
    }

    5022() { // 37_AUTHORIZATION_TOKEN > (COMMON:70)
        return {
            name: 'customers_token',
            u: 'JENNIFER',
            p: 'DAVIS2',
        };
    }

    5023() { // 41_GIT_TESTS  > (COMMON:16)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'dannyAddThisSampleCustomApi',
                    label: 'dannyAddThisSampleCustomApi',
                    path: '/dannyAddThisSampleCustomApi',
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
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            _id: '6380a3ad35aef888e9e2da38',
                        },
                        {
                            name: 'pre_2',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            _id: '6380a3b5c3c02629d49a7ad2',
                        },
                    ],
                    postHooks: [
                        {
                            name: 'post_1',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            _id: '6380a3bc4f9b624bd5582c64',
                        },
                        {
                            name: 'post_2',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            _id: '6380a3c4d0dfade92bbd6d14',
                        },
                    ],
                },
            ],
        };
    }

    5024() { // 24_USERS_AND_PERMISSION > (COMMON:54)
        return {
            find: {
                $and: [{ customer_id: { $in: [4] } }],
            },
            operations: [
                {
                    operation: 'pull',
                    path: 'ages',
                    queryToRemove: {
                        age: 9800,
                    },
                },
            ],
        };
    }

    5025() { // 24_USERS_AND_PERMISSION > (COMMON:55)
        return {
            find: {
                address: 'Ahmedabad',
            },
            operations: [
                {
                    operation: 'pull',
                    path: 'ages',
                    queryToRemove: {
                        age: 98,
                    },
                },
            ],
        };
    }

    5026() { // 41_GIT_TESTS > (COMMON:20)
        return {
            commitMessage: 'From danny first commit',
            commitItems: [],
        };
    }

    5027() { // 41_GIT_TESTS > (COMMON:20)
        return {
            type: 'MONGO_DB',
            name: 'mongo_ins_new',
            label: 'mongo_ins_new',
            connectionString: 'connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10000,
            user: '',
        };
    }

    5028() { // 41_GIT_TESTS > (COMMON:25)
        return {
            instance: '',
            databaseName: 'new_db_car',
            collectionName: 'new_col_engine',
            apiId: '__COLLECTION_SETTINGS__',
            // language=JS
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5029() { // 41_GIT_TESTS > (COMMON:30, TICKET_584:9)
        return {
            properties: {},
            instance: '',
            collectionName: 'new_col_engine',
            databaseName: 'new_db_car',
            propertiesCode: "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n\nlet schema: ISchemaType = {\n    \"id\": EType.number\n};\n\nlet validations: T.IDataValidation[] = [\n];\n\nmodule.exports = { schema, validations };",
            user: '',
        };
    }

    5030() { // 41_GIT_TESTS > (COMMON:27)
        return {
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            amCanUseQueryApi: false,
            instance: '',
            databaseName: 'new_db_car',
            collectionName: 'new_col_engine',
            apiId: 'SCHEMA_GET_ALL',
            instanceApiSettingCode: "import * as T from 'types';\n\n/**\n * moment, _ are global objects available.\n */\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\n    enableCaching: false,\n    amCanUseQueryApi: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    \n    // No value = pick up authProviders from default secret \n    // Empty Array = Only AM authorization required because we are overriding default secret's authProviders\n    // authProviders: [],\n\n};\nmodule.exports = instanceColSetting;",
            user: '',
        };
    }

    5031() { // 41_GIT_TESTS > (COMMON:79)
        return {
            name: 'ev_1',
            isAutomaticallyTriggerOnApiHit: true,
            triggerOnApis: [
                {
                    apiCategory: 'INSTANCES',
                    instanceName: '',
                    databaseName: 'inventory',
                    collectionName: 'customers',
                    instanceApiName: 'SCHEMA_GET_ALL',
                    _id: '637f67ef03be6f4f2ea00b1f',
                },
                {
                    apiCategory: 'INSTANCES',
                    instance: '',
                    databaseName: 'inventory',
                    collectionName: 'customers_strs',
                    instanceApiName: 'SCHEMA_UPDATE_MANY',
                    _id: '637f67ef52e323f0c62cf1b6',
                },
                {
                    apiCategory: 'INSTANCES',
                    instance: '',
                    databaseName: 'inventory',
                    collectionName: 'customers_strs',
                    instanceApiName: 'SCHEMA_POST_COUNT',
                    _id: '637f67efbd0b1bc3437468a9',
                },
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'HASH_DATA',
                    _id: '6385c8697ec7cbcd4b662258',
                },
                {
                    apiCategory: 'SYSTEM_APIS',
                    systemApiName: 'CALL_EXTERNAL_API',
                    _id: '6385c8693506a7b4316d72ea',
                },
                {
                    apiCategory: 'CUSTOM_APIS',
                    customApiName: '',
                    _id: '6385d742e14f66f88ab9fd72',
                },
            ],
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'ls1_ev1',
                    eventListenerTimeoutInMinutes: 50,
                    apiCodeStr: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AACA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                            apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AACA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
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

    5032() { // 41_GIT_TESTS > (COMMON:37)
        return {
            name: 'sc_1',
            label: 'sc_1',
            schedulerTimeoutInMinutes: 500,
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Kinshasa',
                    timeInterval: '*/15 * * * * *',
                    customInterval: null,
                    active: true,
                    id: 4,
                },
                {
                    timeZone: 'Africa/Asmara',
                    timeInterval: '0 0 0 */15 * *',
                    customInterval: null,
                    active: true,
                    id: 5,
                },
            ],
            schedulerCode: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
        };
    }

    5033() { // 41_GIT_TESTS > (COMMON:41)
        return {
            apiId: 'ENCRYPT_DATA',
            preHooks: [
                {
                    name: 'pre_1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '638094b8e52c5fdcec9f8a76',
                },
                {
                    name: 'pre_2',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '638094bf51c09b832e41b2e4',
                },
            ],
            postHooks: [
                {
                    name: 'post_1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '638094c97c822d5f211eb51d',
                },
                {
                    name: 'post_2',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '638094d027b3f1a1b22712a6',
                },
            ],
            user: '',
            active: true,
        };
    }

    5034() { // 41_GIT_TESTS > (COMMON:45)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'GEN_GET_ALL',
            preHooks: [
                {
                    name: 'pre_1',
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    hookCodeJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    hookCodeMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    _id: '6380aa2e62ef7d32d83a6211',
                },
                {
                    name: 'pre_2',
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    hookCodeJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    hookCodeMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    _id: '6380aa351603dd73b6181fef',
                },
            ],
            postHooks: [
                {
                    name: 'post_1',
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    hookCodeJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    hookCodeMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    _id: '6380aa455d5652cbb7e7e56b',
                },
                {
                    name: 'post_2',
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    hookCodeJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    hookCodeMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";;AAGA,KAAK,UAAU,IAAI,CAAC,CAAc;IAC9B,4BAA4B;IAC5B,OAAO,EAAE,KAAK,EAAE,OAAO,EAAE,CAAC;AAC9B,CAAC;AAAA,CAAC;AACF,MAAM,CAAC,OAAO,GAAG,IAAI,CAAC"}',
                    isActive: true,
                    _id: '6380aa4bfeb9a54ece4792a8',
                },
            ],
            user: '',
            active: true,
        };
    }

    5037() { // 41_GIT_TESTS > (COMMON:31E)
        return {
            instance: '',
            databaseName: 'new_db_car',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
        };
    }

    5038() { // 41_GIT_TESTS > (COMMON:24A)
        return {
            instance: '',
            databaseName: 'new_db_car',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: "import * as T from 'types';\n\n/**\n * moment, _ are global objects available.\n */\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\n    enableCaching: false,\n    amCanUseQueryApi: true,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    \n    // No value = pick up authProviders from default secret \n    // Empty Array = Only AM authorization required because we are overriding default secret's authProviders\n    // authProviders: [],\n\n};\nmodule.exports = instanceColSetting;",
            user: '',
        };
    }

    5039() { // 41_GIT_TESTS > (COMMON:31F)
        return {
            instance: '',
            databaseName: 'new_db_car',
            collectionName: 'new_col_engine',
            apiId: '__COLLECTION_SETTINGS__',
        };
    }

    5040() { // 41_GIT_TESTS > (COMMON:31G)
        return {
            instance: '',
            databaseName: 'new_db_car',
            collectionName: 'new_col_engine',
            apiId: 'SCHEMA_GET_ALL',
        };
    }

    5041() { // 41_GIT_TESTS > (COMMON:49B)
        return [
            {
                name: 'customers',
                type: 'collection',
                options: {},
                info: {
                    readOnly: false,
                    uuid: 'ekbU4mabSJqOn1SQDxeLtg==',
                },
                idIndex: {
                    v: 2,
                    key: {
                        _id: 1,
                    },
                    name: '_id_',
                },
                instanceId: '',
                instanceName: 'mongo_ins_new',
                databaseName: 'inventory',
                _id: '-665932035',
                schemaIsGenerated: false,
                collectionSettingIsCreated: false,
                isChangeHappenedInTable: false,
            },
        ];
    }

    5043() { // 41_GIT_TESTS > (COMMON:31G)
        return {
            name: 'Utility_1',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: "class Utility_1 {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utility_1();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class Utility_1 {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utility_1();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utility_1 {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\r\n        return x * y;\r\n    }\r\n}\r\nlet temp = new Utility_1();\r\nmodule.exports = temp;",
                    apiCodeStrMap: '{"version":3,"file":"MainSandbox.js","sourceRoot":"","sources":["MainSandbox.ts"],"names":[],"mappings":";AAAA,MAAM,SAAS;IAEX,GAAG,CAAC,CAAS,EAAE,CAAS;QACpB,OAAO,CAAC,GAAG,CAAC,CAAC;IACjB,CAAC;IAED,KAAK,CAAC,CAAS,EAAE,CAAS;QACtB,OAAO,CAAC,GAAG,CAAC,qBAAqB,CAAC,CAAC;QAEnC,2EAA2E;QAC3E,OAAO,CAAC,GAAG,CAAC,CAAC;IACjB,CAAC;CAEJ;AAED,IAAI,IAAI,GAAG,IAAI,SAAS,EAAE,CAAC;AAC3B,iBAAS,IAAI,CAAC"}',
                    isActive: false,
                    _id: '63860ad168531d4bfa259e8a',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: "class Utility_1 {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utility_1();\nexport = temp;",
                },
            ],
        };
    }

    5044() { // 41_GIT_TESTS > (COMMON:14)
        return {
            name: 'All_select_log_profile',
            isDefault: false,
            active: true,
            supportedApiLog: {},
            functionsLog: {},
            systemApisLog: {},
                        eventLog: {},
            schedulersLog: {},
            apisRegex: {
                allInstances: true,
                allDatabases: true,
                allCollections: true,
                allInstanceApis: true,
                allCustomApis: true,
                allSystemApis: true,
                allEvents: true,
                allSchedulers: true,
            },
            queryParams: {
                instanceNames: [],
                databaseNames: [],
                collectionNames: [],
                supportedApiNames: [],
                customApiNames: [],
                systemApiNames: [],
                eventNames: [],
                schedulerNames: [],
            },
            user: '',
        };
    }

    5045() { // 41_GIT_TESTS > (COMMON:99)
        return {
            name: 'db_migration',
            order: 1232,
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

    5047() { // 41_GIT_TESTS > (COMMON:111)
        return {
            settings: {
                sandbox: {
                    sandboxCount: 1,
                    dependencies: {
                        nodeJS: [
                            {
                                name: 'date-fns',
                                version: '2.29.2',
                                active: true,
                                rowId: '1',
                            },
                        ],
                    },
                },
                dockerFile: '',
            },
        };
    }

    5048() { // 41_GIT_TESTS > (COMMON:117)
        return {
            name: 'group_1',
            active: true,
            apis: {},
            fields: {},
            functions: {},
            apisRegex: {
                allInstances: true,
                allDatabases: true,
                allCollections: true,
                allApis: true,
                allFields: true,
                allFunctions: true,
                allSystemApis: true,
            },
            queryParams: {
                instanceIds: [],
                databaseIds: [],
                collectionIds: [],
                supportedApiIds: [],
                fields: [],
                functions: [],
                systemApis: [],
            },
            user: '',
        };
    }

    5049() { // 41_GIT_TESTS > (COMMON:123)
        return {
            name: 'user_11',
            username: 'user_11',
            apiUserPasswordPath: 'common.apiUserPasswords.default',
            user: '',
        };
    }

    5050() { // 42_DB_COL_API_SETTINGS > (COMMON:1)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypesForAPI = {
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = instanceColSetting;`,
            user: '',
        };
    }

    5051() { // 42_DB_COL_API_SETTINGS > (COMMON:4)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5052() { // 42_DB_COL_API_SETTINGS > (COMMON:7)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5053() { // 42_DB_COL_API_SETTINGS > (COMMON:11)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5054() { // 42_DB_COL_API_SETTINGS > (COMMON:15)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5055() { // 42_DB_COL_API_SETTINGS > (COMMON:20)
        return {
            customer_id: 3101,
            first_name: 'Navnax',
            last_name: 'Kadiya',
            phone: 937651417051,
            last_update: '2022-11-09T14:39:52.000Z',
            pincode: 69089,
            shipping_id: 88,
        };
    }

    5056() { // 42_DB_COL_API_SETTINGS > (COMMON:42)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: true,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5057() { // 42_DB_COL_API_SETTINGS > (COMMON:51)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: true,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5058() { // 42_DB_COL_API_SETTINGS > (COMMON:45)
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: true,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5059() { // 20_SYSTEM_APIS > (COMMON:105)
        return {
            apiId: 'ENCRYPT_DATA',
            sysApiSettingCode: `
                import * as T from 'types';
                let systemApi: T.ISystemApiSettingsTypes = {
                    enableCaching: false,
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = systemApi;
            `,
            user: '',
        };
    }

    5060() { // 20_SYSTEM_APIS > (COMMON:107)
        return {
            apiId: 'ENCRYPT_DATA',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '63bbc0d66358026bbccb7b89',
                },
            ],
            user: '',
            active: true,
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '63bbc0e8aafef205113e13fc',
                },
            ],
        };
    }

    5061() { // 2_GET_ALL > (COMMON:66)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_POST_COUNT',
            user: ST.g.adminUser._id,
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = instanceColSetting;
            `,
        };
    }

    5062() { // 2_GET_ALL > (COMMON:69)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_POST_COUNT',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
        };
    }

    5063() { // 2_GET_ALL > (COMMON:73)
        return [
            {
                name: 'customers',
                instanceName: '',
                databaseName: 'inventory',
            },
        ];
    }

    5064() { // 34_OTHERS_ALL_DB > (COMMON:10)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: '__DATABASE_SETTINGS__',
            apiId: '__DATABASE_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: true,
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    5065() { // 19_CUSTOM_APIS  > (COMMON:205)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeTest',
                    label: 'contentTypeTest',
                    path: '/contentTypeTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    g.logger.log("Logs here");
                    return { hello: "Result here" };
                }
                module.exports = main;
            `,
        };
    }

    5066() { // 27_OTHERS  > (COMMON:117)
        return <ICustomApi_P>{
            settings: {
                sandbox: {
                    sandboxCount: 1,
                    dependencies: {
                        nodeJS: [],
                    },
                },
                dockerFile: '',
                allowedOrigins: ['http://localhost:4627'],
            },
        };
    }

    5067() { // 2_GET_ALL > (COMMON:75)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_POST_COUNT',
            preHooks: [
                {
                    name: 'pre1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.logger.log("Logs from Pre hook");
                        };
                        module.exports = main;
                    `,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.logger.log("Logs from Post hook");
                        };
                        module.exports = main;
                    `,
                    _id: '63bbeceefba539cb7b82b983',
                },
            ],
            user: ST.g.adminUser._id,
            active: true,
        };
    }

    5069() { // 19_CUSTOM_APIS  > (COMMON:212)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'errorListTest',
                    label: 'errorListTest',
                    path: '/errorListTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    throw new Error("Do not call this custom API.");
                }
                module.exports = main;
            `,
        };
    }

    5071() { // 19_CUSTOM_APIS  > (COMMON:215)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'throwString',
                    label: 'throwString',
                    path: '/throwString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    throw 'Throw string error from custom api.';
                }
                module.exports = main;
            `,
        };
    }

    5072() { // 2_GET_ALL  > (COMMON:80)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [
                {
                    name: 'post1',
                    isActive: true,
                    hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return { hello: 'world' };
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

    5073() { // 2_GET_ALL  > (COMMON:81)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'products',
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

    5074() { // 19_CUSTOM_APIS  > (COMMON:215)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'instanceAPICachingTest',
                    label: 'instanceAPICachingTest',
                    path: '/instanceAPICachingTest',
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
                        instance: "mysql_8",
                        collection: "products",
                        database: "inventory",
                        queryParams: {
                            limit: 1
                        }
                    });
                };
                module.exports = main;
            `,
        };
    }

    5078() { // 37_AUTHORIZATION_TOKEN  > (COMMON:72)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'checkAuthTokenInfoCustomAPI',
                    label: 'checkAuthTokenInfoCustomAPI',
                    path: '/checkAuthTokenInfoCustomAPI',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: "$tokenInfo"
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let getAllCustomers = await g.sys.db.gen.getAllGen({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "customers"
                    });
                    return { getAllCustomers };
                }
                module.exports = main;
            `,
        };
    }

    5079() { // 37_AUTHORIZATION_TOKEN > (COMMON:73)
        return [
            {
                name: 'countries_token',
                u: 'INDIA',
                p: '301',
            },
        ];
    }

    5080() { // 2_GET_ALL  > (COMMON:98)
        return {
            instanceName: '',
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
                            return await g.sys.db.getAll({
                                instance: "$instance",
                                collection: "products",
                                database: "inventory",
                                skipHookRunning: false,
                            });
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    5081() { // 34_OTHERS_ALL_DB  > (COMMON:14)
        return {
            name: '', // filled dynamically in PreHook: e.g. 'users_token_mysql', 'users_token_mongodb'
            u: 'JENNIFER',
            p: 'Vincent',
        };
    }

    5082() { // 37_AUTHORIZATION_TOKEN > (COMMON:76)
        return [
            {
                name: 'customers_token',
                u: '',
                p: '',
            },
        ];
    }

    5083() { // 37_AUTHORIZATION_TOKEN > (COMMON:78)
        return {
            apiId: 'ENCRYPT_DATA',
            sysApiSettingCode: `
                import * as T from 'types';
                let systemApi: T.ISystemApiSettingsTypes = {
                    enableCaching: false,
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: "$tokenInfo",
                };
                module.exports = systemApi;
            `,
            user: ST.g.adminUser._id,
        };
    }

    5084() { // 37_AUTHORIZATION_TOKEN > (COMMON:98)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypesForAPI = {
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: "$tokenInfo",
                };
                module.exports = instanceColSetting;`,
            user: ST.g.adminUser._id,
        };
    }


    5086() { // 2_GET_ALL  > (COMMON:102)
        return {
            instanceName: '',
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
                            return "$value";
                        };
                        module.exports = main;
                        `,
                    _id: '63bfdf7b503bfd47ea9bad0d',
                },
            ],
        };
    }

    5087() { // 2_GET_ALL  > (COMMON:102)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: 'SCHEMA_GET_ALL',
            postHooks: [{
                name: 'pre1',
                isActive: true,
                hookCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return "$value";
                        };
                        module.exports = main;
                    `,
                _id: '63bfdf7b503bfd47ea9bad0d',
            }],
            user: ST.g.adminUser._id,
            active: true,
            preHooks: [],
        };
    }

    5088() { // 19_CUSTOM_APIS  > (COMMON:222)
        return {
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'prePostHookReturn',
                    label: 'prePostHookReturn',
                    path: '/prePostHookReturn',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return "Res from Custom API";
                }
                module.exports = main;
            `,
            versions: [
                {
                    _id: '63bfdf7b503bfd47ea9bad0d',
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    let pushTest = await g.sys.db.gen.arrayOperationsGen({\n        instance: 'mongodb',\n        database: 'inventory',\n        collection: 'products',\n        find: {\n            \"owner_id\": 33893\n        },\n        \"operations\": [\n            {\n                \"operation\": \"push\",\n                \"path\": \"attributes.color\",\n                \"dataToPush\": [\n                    \"YELLOW\",\n                    \"SKY_BLUE\"\n                ]\n            }\n        ]\n    });\n    let pullTest = await g.sys.db.gen.arrayOperationsGen({\n        instance: 'mongodb',\n        database: 'inventory',\n        collection: 'products',\n        find: {\n            \"owner_id\": 33893\n        },\n        \"operations\": [\n            {\n                \"operation\": \"pullAll\",\n                \"path\": \"attributes.color\",\n                \"dataToPull\": []\n            }\n        ]\n    });\n    return { pushTest, pullTest };\n};\nmodule.exports = main;",
                    apiCodeStrJS: '',
                    apiCodeStrMap: '',
                    isActive: false,
                    preHooks: [{
                        name: 'pre1',
                        isActive: true,
                        hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                return "$value";
                            };
                            module.exports = main;
                        `,
                        _id: '63bfdf7b503bfd47ea9bad0d',
                    }],
                    postHooks: [],
                },
            ],
        };
    }

}

const temp = new Body5();
export default temp;
