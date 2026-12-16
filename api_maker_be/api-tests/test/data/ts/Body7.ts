import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';
import { EBackendType } from '../../../src/app/enums/shared/EBackendType';
import DATABASES from '../../Utils/Databases';

class Body7 {
    7000() { // 27_OTHERS > (COMMON:180)
        return {
            t_bigint: 29387,
            t_binary: 'a',
            t_bit: 11,
            t_blob: 'qui',
            t_char: 'v',
            t_date: '2023-02-26T23:31:57.660Z',
            t_datetime: '2023-02-27T03:02:11.853Z',
            t_decimal: 43363,
            t_double: 13229,
            t_enum: 'red',
            t_float: 6290,
            t_int: 44707,
            t_integer: 59433,
            t_json: '{}',
            t_longblob: 'voluptatibus',
            t_longtest: 'sunt',
            t_mediumblob: 'illum',
            t_mediumint: 97261,
            t_mediumtext: 'Voluptatum.',
            t_numeric: 33224,
            t_real: 3850,
            t_set: 'qq',
            t_smallint: 8,
            t_text: 'Face rferendis.',
            t_time: '16:54:54',
            t_timestamp: '2023-02-27T03:39:32.237Z',
            t_tinyblob: 'adipisci',
            t_tinyint: 6,
            t_tinytext: 'consec',
            t_varbinary: 'reiciendis',
            t_varchar: 'accusantium',
        };
    }

    7002() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (MONGODB:1)
        return {
            first_name: 'BKK',
            last_name: 'KK',
            phone: '9843734534',
            last_update: '2021-09-10T03:33:24.353Z',
            pincode: 42187,
            shipping_id: 23,
            anotherField: 'Dev',
            anotherField1: 'Dev',
            anotherField2: 'Dev',
        };
    }

    7003() { // 27_OTHERS > (COMMON:186)
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            collectionName: 'abcd',
            databaseName: 'abcd',
            propertiesCode: `
                import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    customer_id: {
                        conversions: {
                            conversionFun: () => {
                                const fs = require('fs');
                            }
                        }
                    }
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    7004() { // 27_OTHERS > (COMMON:187)
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            collectionName: 'abcd',
            databaseName: 'abcd',
            propertiesCode: `
                import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    customer_id: {
                        validations: {
                            validatorFun: () => {
                                console.log(require(__filename));
                            }
                        }
                    }
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    7005() { // 27_OTHERS > (COMMON:188)
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            collectionName: 'abcd',
            databaseName: 'abcd',
            propertiesCode: `
                import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    customer_id: {
                        conversions: {
                            conversionFun: () => {
                                console.log(require(__filename));
                            }
                        }
                    }
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    7006() { // 27_OTHERS > (COMMON:189)
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            collectionName: 'abcd',
            databaseName: 'abcd',
            propertiesCode: `
                import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    customer_id: {
                        validations: {
                            validatorFun: () => {
                                const fs = require('fs');
                            }
                        }
                    }
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    7007() { // 27_OTHERS > (COMMON:1)
        return {
            createdAt: new Date(),
            data: {
                first_name: 'Maida',
                last_name: 'Lukas',
                phone: '9893786534',
                last_update: '2021-09-10T03:33:24.353Z',
                pincode: 42187,
                shipping_id: 94651,
            },
        };
    }

    7008() { // 27_OTHERS > (COMMON:190)
        return {
            name: 'UIShowProperErrorLine',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: `
                class UIShowProperErrorLine {
                    add(x: number, y: number) {
                        return (<any>null).split(',');
                    }
                }
                let temp = new UIShowProperErrorLine();
                export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `
                class UIShowProperErrorLine {
                    add(x: number, y: number) {
                        return (<any>null).split(',');
                    }
                }
                let temp = new UIShowProperErrorLine();
                export = temp;
            `,
                },
            ],
        };
    }

    7009() { // 27_OTHERS > (COMMON:191)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'UIShowProperErrorLineCustomAPI',
                    label: 'UIShowProperErrorLineCustomAPI',
                    path: '/UIShowProperErrorLineCustomAPI',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            import * as calc from 'utils/UIShowProperErrorLine'
            async function main(g:T.IAMGlobal) {
                return calc.add(1,2);
            };
            module.exports = main;`,
        };
    }

    7010() { // 22_UTILITY > (COMMON:27)
        return {
            name: 'WithoutGivenPath',
            folderPath: '',
            user: '',
            utilityClassCode: `
                class WithoutGivenPath {
                    add(x: number, y: number) {
                        return x+y;
                    }
                }
                let temp = new WithoutGivenPath();
                export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `
                class WithoutGivenPath {
                    add(x: number, y: number) {
                        return x+y;
                    }
                }
                let temp = new WithoutGivenPath();
                export = temp;
            `,
                },
            ],
        };
    }

    7011() { // 27_OTHERS > (COMMON:195)
        return {
            properties: {},
            instanceName: `${ST.g.instances.mongodb.name}`,
            collectionName: 'date_comparison',
            databaseName: 'date_comparison',
            propertiesCode: `
                import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
                import * as T from 'types';
                let schema: ISchemaType = {
                    customer_id: {
                        __type: EType.number,
                        isAutoIncrementByAM: {
                            start: 100,
                            step: 1
                        }
                    },
                    last_login: {
                        __type: EType.date
                    }
                };
                let validations: T.IDataValidation[] = [];
                module.exports = { schema, validations };
            `,
            user: `${ST.g.adminUser._id}`,
        };
    }

    7012() { // 19_custom_apis > (COMMON:323)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'changeCustomAPIName',
                    label: 'changeCustomAPIName',
                    path: '/changeCustomAPIName',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return 10;
            };
            module.exports = main;`,
        };
    }

    7013() { // 20_SYSTEM_APIS > (COMMON:158)
        return [
            {
                type: 'sequential',
                data: [
                    {
                        url: 'http://127.0.0.1:48246/api/schema/test/mongodb/inventory/countries/save-single-or-multiple',
                        method: 'POST',
                        id: 'country',
                        body: {
                            country_name: 'FINLAND',
                            id: 9999,
                        },
                        postProcess: [{
                            from: 'country.output.data.id',
                            to: 'state.body.country_id',
                        }],
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                    {
                        url: 'http://127.0.0.1:48246/api/schema/test/mongodb/inventory/states/save-single-or-multiple',
                        method: 'POST',
                        body: {
                            state_name: 'Odisha',
                            id: 8888,
                        },
                        id: 'state',
                        postProcess: [{
                            from: 'state.output.data.id',
                            to: 'city.body.state_id',
                        }],
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                    {
                        url: 'http://127.0.0.1:48246/api/schema/test/mongodb/inventory/cities/save-single-or-multiple',
                        method: 'POST',
                        body: {
                            city_name: 'Cuttack',
                            id: 7777,
                        },
                        id: 'city',
                        headers: {
                            'x-am-authorization': '',
                        },
                    },
                ],
            },
            {
                type: 'parallel',
                data: [
                    {
                        url: 'https://www.google.com/',
                        method: 'GET',
                    },
                    {
                        url: 'https://www.google.com/',
                        method: 'GET',
                    },
                ],
            },
        ];
    }

    7014() { // 19_CUSTOM_APIS > (COMMON:327)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwObjectError',
                    label: 'throwObjectError',
                    path: '/throwObjectError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw {'hello': 'world'};
            };
            module.exports = main;`,
        };
    }

    7015() { // 19_CUSTOM_APIS > (COMMON:329)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwTwoObjectError',
                    label: 'throwTwoObjectError',
                    path: '/throwTwoObjectError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw [{'hello': 'world'},{'one': 'two'}];
            };
            module.exports = main;`,
        };
    }

    7017() { // 19_CUSTOM_APIS > (COMMON:333)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwStringError',
                    label: 'throwStringError',
                    path: '/throwStringError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw "['Bhavesh'], 007";
            };
            module.exports = main;`,
        };
    }

    7018() { // 19_CUSTOM_APIS > (COMMON:335)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwBooleanError',
                    label: 'throwBooleanError',
                    path: '/throwBooleanError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw true;
            };
            module.exports = main;`,
        };
    }

    7019() { // 19_CUSTOM_APIS > (COMMON:337)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwNullError',
                    label: 'throwNullError',
                    path: '/throwNullError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw null;
            };
            module.exports = main;`,
        };
    }

    7020() { // 19_CUSTOM_APIS > (COMMON:339)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwUndefinedError',
                    label: 'throwUndefinedError',
                    path: '/throwUndefinedError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw undefined;
            };
            module.exports = main;`,
        };
    }

    7021() { // 19_CUSTOM_APIS > (COMMON:341)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwFloatNumberError',
                    label: 'throwFloatNumberError',
                    path: '/throwFloatNumberError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw 11.11;
            };
            module.exports = main;`,
        };
    }

    7022() { // 19_CUSTOM_APIS > (COMMON:343)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwNewDateError',
                    label: 'throwNewDateError',
                    path: '/throwNewDateError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw new Date();
            };
            module.exports = main;`,
        };
    }

    7023() { // 19_CUSTOM_APIS > (COMMON:345)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwErrorAndCheckLineNumber',
                    label: 'throwErrorAndCheckLineNumber',
                    path: '/throwErrorAndCheckLineNumber',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw [
                    new Date(),
                    (<any>null).split(',')
                ];
            };
            module.exports = main;`,
        };
    }

    7024() { // 19_CUSTOM_APIS > (COMMON:347)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'throwSymbolError',
                    label: 'throwSymbolError',
                    path: '/throwSymbolError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                throw Symbol(11.11);
            };
            module.exports = main;`,
        };
    }

    7025() { // 41_GIT_TESTS > (COMMON:186)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'customAPISampleForDannyUser',
                    label: 'customAPISampleForDannyUser',
                    path: '/customAPISampleForDannyUser',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return 'hello';
            };
            module.exports = main;`,
        };
    }

    7026() { // 41_GIT_TESTS > (COMMON:187)
        return {
            name: 'GitTest1',
            user: '',
            testCaseDescription: '[{\"insert\":\"### API \"},{\"insert\":\"Documentation\",\"attributes\":{\"bold\":true}},{\"insert\":\"\\n\"}]',
            testCaseType: 'CUSTOM_APIS',
            customApiName: 'customAPISampleForDannyUser',
            testItemId: '',
            testCaseCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';
                import * as assert from 'node:assert';
                module.exports = [{
                    name: 'Test case name 1',
                    code: async (g: T.IAMGlobal) => {
                        assert.strictEqual(10, 10);
                    }
                }];
            `,
            mocks: [
                {
                    method: 'SCHEMA_GET_ALL',
                    mockReturnType: 'object',
                    conditionArr: [],
                    mockReturnValue: '',
                    _id: '646afbc3cb67063f8f1df94e',
                },
            ],
        };
    }

    7031() { // 22_UTILITY > (COMMON:28)
        return {
            name: 'UtilityNameAndClassNameAreDifferent',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: `
                class UNCND {
                    add(x: number, y: number) {
                        return x+y;
                    }
                }
                let temp = new UNCND();
                export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `
                class UNCND {
                    add(x: number, y: number) {
                        return x+y;
                    }
                }
                let temp = new UNCND();
                export = temp;
            `,
                },
            ],
        };
    }

    7032() { // 22_UTILITY > (COMMON:29)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'differentClassNameAndUtilityName',
                    label: 'differentClassNameAndUtilityName',
                    path: '/differentClassNameAndUtilityName',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            import * as calc from 'utils/UtilityNameAndClassNameAreDifferent';
            async function main(g:T.IAMGlobal) {
                return calc.add(1,3);
            };
            module.exports = main;`,
        };
    }

    7033() { // 22_UTILITY > (COMMON:208)
        return {
            name: 'KRISHNA',
            email: 'krishna@example.com',
            apiPath: 'krishna',
            password: 'U2FsdGVkX19Zwf/IZqhlPLeLeKwHHzGVbqqz/zqMXyo=', // bkk123
            user: '',
            userType: 'DEVELOPER',
        };
    }

    7034() { // 22_UTILITY > (COMMON:210)
        return {
            keyName: 'SAVA:API_MAKER:Custom_api:sleepTime',
            ttl: null,
            redisCodeStr: '{}',
        };
    }

    7035() { // 22_UTILITY > (COMMON:211)
        return {
            data: [
                'SAVA',
                'SAVA:API_MAKER',
                'SAVA:API_MAKER',
                'SAVA:API_MAKER:Custom_api',
                'SAVA:API_MAKER:Custom_api:sleepTime',
            ],
        };
    }

    7036() { // 19_CUSTOM_APIS > (COMMON:349)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'responseContentTypeImage',
                    label: 'responseContentTypeImage',
                    path: '/responseContentTypeImage',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                g.res.contentType = 'image/gif';
                return \`data:image/gif;base64,R0lGODlhAQABAIAAAP///////yH5BAEKAAEALAAAAAABAAEAAAICTAEAOwA=\`
            };
            module.exports = main;`,
        };
    }

    7037() { // 19_CUSTOM_APIS > (COMMON:351)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'responseContentTypeUnknown',
                    label: 'responseContentTypeUnknown',
                    path: '/responseContentTypeUnknown',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                g.res.contentType = 'asdf';
                return \`data:asdf;base64,R0lGODlhAQABAIAAAP///////yH5BAEKAAEALAAAAAABAAEAAAICTAEAOwA=\`
            };
            module.exports = main;`,
        };
    }

    7038() { // 19_CUSTOM_APIS > (COMMON:353)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'checkDeepSourceKey',
                    label: 'checkDeepSourceKey',
                    path: '/checkDeepSourceKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return await g.sys.db.getAll({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        deep: 'owner_id'
                    }
                });
            };
            module.exports = main;`,
        };
    }

    7039() { // 19_CUSTOM_APIS > (COMMON:355)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'checkDoubleDeepSourceKey',
                    label: 'checkDoubleDeepSourceKey',
                    path: '/checkDoubleDeepSourceKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return await g.sys.db.getAll({
                        instance: "mongodb",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            deep: 'owner_id,owner_id.shipping_id'
                        }
                    });
                };
                module.exports = main;`,
        };
    }

    7040() { // 19_CUSTOM_APIS > (COMMON:357)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'checkErrorInDeepSourceKey',
                    label: 'checkErrorInDeepSourceKey',
                    path: '/checkErrorInDeepSourceKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let e0 =  await g.sys.db.getAll({ // third level deep
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            deep: 'owner_id, owner_id.shipping_id, owner_id.shipping_id.customer_id'
                        }
                    }, true);
                    let e1 =  await g.sys.db.getAll({ // given wrong column name
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            deep: 'asdf'
                        }
                    }, true);
                    let e2 =  await g.sys.db.getAll({ // given one right and another wrong column name
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            deep: 'owner_id, asdf'
                        }
                    }, true);
                    let e3 =  await g.sys.db.getAll({  // do not provide ins, col, db details in schema
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            deep: 'owner_id, owner_id.last_name'
                        }
                    }, true);
                    return {e0, e1, e2, e3};
                };
                module.exports = main;`,
        };
    }

    7041() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (COMMON:44)
        return [
            {
                first_name: 'Caden',
                last_name: 'Beau',
                last_update: '2023-06-08T12:14:32.691Z',
                phone: '9382930058',
                pincode: 10101010,
                shipping_id: 215693206,
            },
            {
                first_name: 'Norval',
            },
        ];
    }

    7044() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:22)
        return {
            find: {
                customer_id: 5,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 90,
                            birth_year: 1961,
                            country_id: 'JORDAN',
                        },
                    ],
                    position: 1,
                },
                {
                    operation: 'push',
                    path: 'hobbies',
                    dataToPush: [
                        'Tracking',
                    ],
                    position: 0,
                },
            ],
        };
    }

    7045() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:23)
        return {
            find: {
                customer_id: 5,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 101,
                            birth_year: 1910,
                            country_id: 'Belgium',
                        },
                    ],
                    sort: {
                        age: 1,
                    },
                },
            ],
        };
    }

    7046() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:24)
        return {
            find: {
                customer_id: 5,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 201,
                            birth_year: 1910,
                            country_id: 'JK',
                        },
                        {
                            age: 202,
                            birth_year: 1910,
                            country_id: 'EARTH',
                        },
                        {
                            age: 203,
                            birth_year: 1910,
                            country_id: 'PLUTO',
                        },
                    ],
                    slice: 5,
                },
            ],
        };
    }

    7047() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:25)
        return {
            find: {
                customer_id: 5,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 987,
                            birth_year: 1910,
                            country_id: 'NewZealand',
                        },
                    ],
                    position: 0,
                    slice: -1,
                },
            ],
        };
    }

    7048() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:26)
        return {
            find: {
                customer_id: 5,
            },
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: [
                        {
                            age: 800,
                            birth_year: 1910,
                            country_id: 'Ireland',
                        },
                    ],
                    slice: 0,
                },
            ],
        };
    }

    7049() { // 7_QUERY > (COMMON:69)
        return {
            find: {
                owner_id: {
                    $gte: 1,
                    $lte: 5,
                },
            },
            select: 'owner_id',
        };
    }

    7050() { // 7_QUERY > (COMMON:70)
        return {
            find: {},
            deep: 'owner_id',
        };
    }

    7051() { // 7_QUERY > (COMMON:71)
        return {
            find: {},
            deep: 'owner_id, owner_id.shipping_id',
        };
    }

    7052() { // 7_QUERY > (COMMON:72)
        return {
            find: {},
            deep: 'asdf',
        };
    }

    7053() { // 7_QUERY > (COMMON:73)
        return {
            find: {},
            deep: 'owner_id, customer_id',
        };
    }

    7054() { // 7_QUERY > (COMMON:74)
        return {
            find: {},
            deep: 'owner_id, owner_id.last_name',
        };
    }

    7055() { // 27_OTHERS > (COMMON:215)
        return {
            find: {
                'first_name.customer_id.customer_id': 1,
            },
            deep: 'first_name, first_name.customer_id',
        };
    }

    7058() { // 20_SYSTEM_APIS > (COMMON:162)
        const keysCode = `
            import * as T from 'types';
            declare let module: any;
            let Secret: T.ISecretType = {
                common: {
                    Bhavesh: "owner",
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

    7059() { // 34_OTHERS_ALL_DB  > (COMMON:41)
        return {
            user: ST.g.adminUser._id,
            sysApiSettingCode: `
                import * as T from 'types';
                let systemApi: T.ISystemApiSettingsTypes = {
                    enableCaching: false, // need to provide external redis settings from root user.
                    acceptOnlyEncryptedData: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: ['managers_token']
                }
                module.exports = systemApi;
            `,
            apiId: 'GET_TABLE_META',
        };
    }

    7060() { // 34_OTHERS_ALL_DB  > (COMMON:42)
        return {
            name: 'managers_token',
            u: 'CHIS',
            p: '104',
        };
    }

    7061() { // 43_TICKET_726  > (INSTANCE_API:1)
        return {
            name: 'renameInstance',
            isAutomaticallyTriggerOnApiHit: true,
            user: `${ST.g.adminUser._id}`,
            triggerOnApis: [
                {
                    apiCategory: 'INSTANCES',
                    instanceName: 'mongodb',
                    databaseName: 'inventory',
                    collectionName: 'customers',
                    instanceApiName: 'SCHEMA_GET_ALL',
                    nameUI: 'Get all - schema',
                    _id: '64b4dc28dc4c3578b84a0b91',
                },
            ],
        };
    }

    7062() { // 43_TICKET_726  > (INSTANCE_API:2)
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
                    'mongodb',
                ],
                databaseNames: [
                    'mongodb:inventory',
                ],
                collectionNames: [
                    'mongodb:inventory:customers',
                ],
                supportedApiNames: [
                    'mongodb:inventory:customers:SCHEMA_GET_ALL',
                ],
                fields: [
                    'mongodb:inventory:customers:customer_id',
                ],
            },
        };
    }

    7063() { // 43_TICKET_726  > (INSTANCE_API:3)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            preHooks: [
                {
                    name: 'pre101',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // g.req.body = modify/validate request body in pre hooks\n    // g.req.output = modify/assign response in post hooks\n\n    // if you return from pre/post hook, it will be returned as response and it will stop execution.\n    // for stream APIs we can not return response to user from post hook because API response is already sent.\n    // return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '64b4e15e5b947a67b30f166d',
                },
            ],
            postHooks: [
                {
                    name: 'post101',
                    isActive: true,
                    hookCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\n\nasync function main(g: T.IAMGlobal) {\n    // g.req.body = modify/validate request body in pre hooks\n    // g.req.output = modify/assign response in post hooks\n\n    // if you return from pre/post hook, it will be returned as response and it will stop execution.\n    // for stream APIs we can not return response to user from post hook because API response is already sent.\n    // return { hello: 'world' };\n};\nmodule.exports = main;",
                    _id: '64b4e15e5b947a67b30f166d',
                },
            ],
            user: `${ST.g.adminUser._id}`,
            active: true,
        };
    }

    7064() { // 43_TICKET_726  > (INSTANCE_API:4)
        return {
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: 'SCHEMA_GET_ALL',
            instanceApiSettingCode: "import * as T from 'types';\n\nlet instanceColSetting: T.IInstanceApiSettingsTypesForAPI = {\n    acceptOnlyEncryptedData: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    \n    // No value = pickup authProviders from default secret \n    // Empty Array = Only AM authorization required because we are overriding default secret's authProviders\n    // authProviders: [],\n\n};\nmodule.exports = instanceColSetting;",
            user: `${ST.g.adminUser._id}`,
        };
    }

    7065() { // 43_TICKET_726  > (INSTANCE_API:7)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {
                'mongodb:inventory:customers:SCHEMA_GET_ALL': {
                    saveResponseInLog: true,
                },
            },
            functionsLog: {},
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allCustomApis: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                instanceNames: ['mongodb'],
                databaseNames: ['mongodb:inventory'],
                collectionNames: ['mongodb:inventory:customers'],
                supportedApiNames: ['mongodb:inventory:customers:SCHEMA_GET_ALL'],
            },
        };
    }

    7066() { // 43_TICKET_726  > (INSTANCE_API:8)
        return {
            user: `${ST.g.adminUser._id}`,
            apiCategory: 'INSTANCES',
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            instanceApiName: 'SCHEMA_GET_ALL',
        };
    }

    7067() { // 43_TICKET_726  > (INSTANCE_API:9)
        return {
            find: {
                user: `${ST.g.adminUser._id}`,
                active: true,
            },
            select: {},
        };
    }

    7068() { // 43_TICKET_726  > (INSTANCE_API:20)
        return [
            {
                user: `${ST.g.adminUser._id}`,
                name: 'customers',
                type: 'collection',
                options: {},
                info: {
                    readOnly: false,
                    uuid: '757396c0-7be5-4c12-83af-f9271d24a4ae',
                },
                idIndex: {
                    v: 2,
                    key: {
                        _id: 1,
                    },
                    name: '_id_',
                },
                instanceName: 'mongodb11',
                databaseName: 'inventory',
                _id: 'mongodb11:inventory:customers',
                schemaIsGenerated: true,
                collectionSettingIsCreated: false,
                isChangeHappenedInTable: false,
            },
        ];
    }

    7069() { // 43_TICKET_726 > (CUSTOM_API:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'ticket726',
                    label: 'ticket726',
                    path: '/ticket726',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return "Hello from custom API.";
            };
            module.exports = main;`,
        };
    }

    7070() { // 43_TICKET_726 > (CUSTOM_API:2)
        return {
            name: 'CCAI',
            isAutomaticallyTriggerOnApiHit: true,
            triggerOnApis: [
                {
                    apiCategory: 'CUSTOM_APIS',
                    customApiName: 'ticket726',
                    _id: '64b62af5427dc8f1e3b5e7b1',
                },
            ],
            user: '',
            active: true,
            eventListeners: [],
            __v: 0,
        };
    }

    7071() { // 43_TICKET_726  > (CUSTOM_API:5)
        return {
            user: `${ST.g.adminUser._id}`,
            apiCategory: 'CUSTOM_APIS',
            customApiName: 'ticket726',
        };
    }

    7072() { // 43_TICKET_726  > (COMMON:7)
        return {
            user: `${ST.g.adminUser._id}`,
            apiCategory: 'WEB_SOCKET_EVENT',
            name: 'ws_name',
        };
    }

    7073() { // 43_TICKET_726  > (COMMON:16)
        return {
            name: 'renameUC',
            folderPath: 'utils/',
            user: `${ST.g.adminUser._id}`,
            utilityClassCode: 'class renameUC {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        return x * y;\n    }\n\n}\n\nlet temp = new renameUC();\nexport = temp;',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: 'class renameUC {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        return x * y;\n    }\n\n}\n\nlet temp = new renameUC();\nexport = temp;',
                },
            ],
        };
    }

    7074() { // 43_TICKET_726  > (COMMON:17)
        return {
            name: 'firstTest',
            user: `${ST.g.adminUser._id}`,
            testCaseDescription: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            testCaseType: 'UTILITY_CLASS',
            utilityClassName: 'renameUC',
            testCaseCode: "import * as T from 'types';\nimport * as db from 'db-interfaces';\nimport * as assert from 'node:assert';\n\nmodule.exports = [{\n    name: 'Test case name 1',\n    code: async (g: T.IAMGlobal) => {\n        assert.strictEqual(10, 10);\n    }\n}];",
            mocks: [],
        };
    }

    7075() { // 43_TICKET_726  > (COMMON:23)
        return {
            name: 'Mahesh',
            username: 'mahesh',
            apiUserPasswordPath: 'common.apiUserPasswords.default',
            user: `${ST.g.adminUser._id}`,
        };
    }

    7076() { // 43_TICKET_726  > (COMMON:29)
        return {
            name: 'schedulerFirst',
            schedulerTimeoutInMinutes: null,
            isActive: true,
            user: `${ST.g.adminUser._id}`,
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '* * * * * *',
                    customInterval: null,
                    active: true,
                    id: 1,
                },
            ],
            schedulerCode: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
        };
    }

    7081() { // 43_TICKET_726  > (CUSTOM_API:4)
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
            webSocketEventsLog: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allCustomApis: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                customApiNames: ['ticket726'],
            },
        };
    }

    7082() { // 43_TICKET_726  > (CUSTOM_API:3)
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
                customApiNames: [
                    'ticket726',
                ],
            },
        };
    }

    7083() { // 43_TICKET_726  > (COMMON:2)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {},
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allCustomApis: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                eventNames: ['renameInstance'],
            },
        };
    }

    7084() { // 43_TICKET_726  > (COMMON:9)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {},
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {
                'WebSocket Events:ws_name': {
                    saveResponseInLog: true,
                },
            },
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allCustomApis: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                webSocketEventNames: ['WebSocket Events:ws_name'],
            },
        };
    }

    7085() { // 43_TICKET_726  > (COMMON:8)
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
                webSocketEventNames: [
                    'WebSocket Events:ws_name',
                ],
            },
        };
    }

    7086() { // 43_TICKET_726  > (COMMON:30)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {},
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {},
            apisRegex: {
                allInstances: false,
                allDatabases: false,
                allCollections: false,
                allInstanceApis: false,
                allCustomApis: false,
                allSystemApis: false,
                allEvents: false,
                allSchedulers: false,
                allWebSocketEvents: false,
            },
            queryParams: {
                schedulerNames: ['schedulerFirst'],
            },
        };
    }

    7089() { // 43_TICKET_726  > (COMMON:35)
        return {
            user: `${ST.g.adminUser._id}`,
            apiCategory: 'INSTANCES',
            instanceName: 'mongodb',
            databaseName: 'inventory',
            collectionName: 'customers',
            instanceApiName: 'SCHEMA_GET_ALL',
        };
    }

    7090() { // 43_TICKET_726  > (CUSTOM_API:5)
        return {
            user: `${ST.g.adminUser._id}`,
            apiCategory: 'CUSTOM_APIS',
            customApiName: 'sleepTime',
        };
    }

    7091() { // 43_TICKET_726  > (COMMON:36)
        return {
            user: `${ST.g.adminUser._id}`,
            name: 'renameInstance',
            isDefault: true,
            active: true,
            supportedApiLog: {},
            functionsLog: {
                sleepTime: {
                    saveResponseInLog: true,
                },
            },
            systemApisLog: {},
            eventLog: {},
            schedulersLog: {},
            webSocketEventsLog: {
                'Instance APIs:mongodb:inventory:customers:Get all - schema': {
                    saveResponseInLog: true,
                },
                'Custom APIs:sleepTime': {
                    saveResponseInLog: true,
                },
            },
            apisRegex: {},
            queryParams: {
                customApiNames: [
                    'sleepTime',
                ],
                webSocketEventNames: [
                    'Instance APIs:mongodb:inventory:customers:Get all - schema',
                    'Custom APIs:sleepTime',
                ],
            },
        };
    }

    7042() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (COMMON:47)
        return {
            state_id: {
                id: 981,
                state_name: 'LOO',
                country_id: {
                    id: 456,
                    country_name: 'Malaysia',
                },
            },
            id: 501,
            city_name: 'ABROAD',
        };
    }

    7043() { // 17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (COMMON:50)
        return {
            state_id: {
                id: 981,
                state_name: 'LOO',
                country_id: {
                    id: 301,
                    country_name: 'Belgium', // we update the country_name but due to error while save the city the country update will revert.
                },
            },
            id: 9525,
            city_name: 'ABROAD',
        };
    }
}

const temp = new Body7();
export default temp;
