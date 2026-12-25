import * as mongodb from 'mongodb';
import { EAPIIdEnum } from '../../../src/assets/schema-types/types';
import S from '../../../Settings';
import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';

class Body1 {
    1000() {
        return [{
            first_name: 'JAMES',
            last_name: 'BOND',
            phone: 1123456489,
            pincode: 989898,
            shipping_id: 2,
            last_update: '2006-02-15T04:34:00.000Z',
        }, {
            first_name: 'JAMES2',
            last_name: 'BOND2',
            phone: 1123454789,
            pincode: 989898,
            shipping_id: 2,
            last_update: '2006-02-14T04:35:00.000Z',
        }];
    }

    1001(tab) {
        return {
            api: {
                id: 'SCHEMA_POST_BULK_INSERT',
                name: 'Save single|multiple - schema',
                url: '/mongodb/inventory/customers/save-single-or-multiple',
                category: 'SCHEMA',
                categoryRedis: 'MODIFY_DATA',
                requestMethod: 'POST',
                headers: [
                    {
                        name: 'x-am-response-case',
                        type: 'dropdown',
                        readonlyKey: true,
                        readonlyValue: false,
                        required: false,
                        valueArr: [
                            'noChange',
                            'camelCase',
                            'capitalCase',
                            'constantCase',
                            'dotCase',
                            'headerCase',
                            'noCase',
                            'paramCase',
                            'pascalCase',
                            'pathCase',
                            'sentenceCase',
                            'snakeCase',
                        ],
                        value: 'noChange',
                        nonRemovable: true,
                        isChecked: true,
                    },
                    {
                        name: 'x-am-response-object-type',
                        type: 'dropdown',
                        readonlyKey: true,
                        readonlyValue: false,
                        required: false,
                        valueArr: [
                            'no_action',
                            'make_flat',
                        ],
                        value: 'no_action',
                        nonRemovable: true,
                        isChecked: true,
                    },
                    {
                        name: 'x-am-meta',
                        type: 'boolean',
                        readonlyKey: true,
                        readonlyValue: false,
                        required: false,
                        value: 'false',
                        nonRemovable: true,
                        isChecked: true,
                    },
                    {
                        name: 'x-am-secret',
                        type: 'secret',
                        readonlyKey: true,
                        readonlyValue: false,
                        required: false,
                        value: '67dfd51bf056fbaa8f812ffa',
                        nonRemovable: true,
                        valueTemp: {
                            _id: '67dfd51bf056fbaa8f812ffa',
                            name: 'S3 Service',
                            isDefault: true,
                        },
                        isChecked: true,
                    },
                ],
                params: [],
                reqBodyFormData: [
                    {
                        name: '',
                        type: 'text',
                        required: false,
                        readonlyKey: false,
                        readonlyValue: false,
                        nonRemovable: false,
                        isChecked: true,
                    },
                ],
                autoAddReqBodyFormData: true,
                requestBodyTypeSupported: [
                    'JSON',
                    'FORM_DATA',
                ],
                isHavingBody: true,
                autoAddHeaders: true,
                autoAddParams: false,
                autoAddQueryParams: true,
                isHavingCode: false,
                apiAccessType: 'TOKEN_ACCESS',
                enableCaching: false,
                acceptOnlyEncryptedData: false,
                instanceName: tab.tabSettings.ins,
                databaseName: ST.databases.inventory,
                collectionName: ST.tables.customers,
                instanceApiName: 'SCHEMA_POST_BULK_INSERT',
                _id: 'mongodb:inventory:customers:SCHEMA_POST_BULK_INSERT',
                collectionId: 'mongodb:inventory:customers',
                codeVersions: [
                    {
                        version: '-1',
                        name: 'Original',
                        apiCodeStr: '',
                        isActive: true,
                        preHooks: [],
                        postHooks: [],
                    },
                ],
                instanceApiSettings: null,
                instanceApiHooks: null,
                hasAmAuth: true,
                nameForApiListUI: 'Save single|multiple',
                requestBodyType: 'JSON',
                code: '',
                isCodeTabSet: true,
                apiUser: {
                    _id: '67dfd515f056fbaa8f812fdf',
                    name: 'Default',
                    username: 'default',
                    active: true,
                },
                reqBody: '',
            },
            mode: 'FULL',
            type: 'SINGLE',
            adminId: ST.g.adminUser._id.toString(),
            categoryId: 'INSTANCES',
            apiPath: ST.g.adminUser.apiPath,
            rowsCount: 1,
            id: EAPIIdEnum.SCHEMA_POST_BULK_INSERT,
        };
    }

    1004() {
        return [{
            first_name: 'Weldon',
            last_name: 'Hudson',
            last_update: '2021-09-09T10:02:33.525Z',
            phone: 84603528188,
            pincode: 342533,
        }];
    }

    1005() {
        return {
            first_name: 'Maida',
            last_name: 'Lukas',
            phone: '9893786534',
            last_update: '2021-09-10T03:33:24.353Z',
            pincode: 42187,
            shipping_id: 94651,
        };
    }

    1006() {
        return [
            {
                first_name: 'Hosea',
                last_name: 'Leon',
                phone: '9571481410',
                pincode: 787878,
                shipping_id: 8,
                last_update: '2021-06-06T09:07:21.373Z',
            },
            {
                first_name: 'Jack',
                last_name2: 'Guadalupe',
                phone2: '9889574414',
                pincode: 787878,
                shipping_id: 8,
                last_update: '2021-06-06T12:22:10.107Z',
            },
        ];
    }

    1007() {
        return [
            {
                last_name: 'Esteban',
                phone: '918046534243',
                last_update: '2021-08-05T15:37:53.846Z',
                pincode: 25242,
                shipping_id: 36771,
            },
            {
                first_name: 'Alice',
                phone: '967422705154',
                last_update: '2021-08-06T03:17:43.944Z',
                pincode: 70853,
                shipping_id: 57934,
            },
        ];
    }

    1008() {
        return {
            category_id: 23,
            created_att: 'eaque',
            descriptioen: 'Direct',
            id: 33,
            image_url: 'http://placeimg.com/640/480/technics',
            name: 'Theo',
            owner_id: 75177,
            price: 36179,
            status: '36266',
            quantity: '97125',
        };
    }

    1009() {
        return {
            first_name: 'To get something you never had, You have to do something you never did.To get something you never had, You have to do something you never did.',
            last_name: 'Ahmad',
            last_update: '2021-09-08T23:57:21.610Z',
            phone: '92504732035',
            pincode: 92727,
            shipping_id: 91081,
        };
    }

    1010() {
        return {
            first_name: 'Guadalupe',
            last_name: 'Angelica',
            last_update: '2021-07-24T23:30:03.483Z',
            phone: '98765848789',
            pincode: 17922,
            shipping_id: 32426,
        };
    }

    1011() {
        return {
            first_name: 'Garrisonerw',
            last_name: 'Jaclyn',
            customer_id: 2,
            phone: 123456789,
            last_update: '2006-02-15T04:34:33.827Z',
            pincode: 100050,
        };
    }

    1012() {
        return [
            {
                first_name: 'Clint',
                last_name: 'Pasquale',
                last_update: '2021-09-15T14:05:02.580Z',
                phone: '9611945847',
                pincode: 73322,
                shipping_id: 96857,
            },
            {
                first_name: 'Herbert',
                last_name: 'Tyler',
                last_update: '2021-09-15T22:39:16.705Z',
                phone: '9318094787',
                pincode: 90798,
                shipping_id: 19330,
            },
        ];
    }

    1013() { // DELETE > (COMMON:1) (MONGODB:1)
        return [
            {
                first_name: 'Salvatore',
                last_name: 'Dorian',
                phone: '9991242164',
                last_update: '2021-11-30T10:23:56.843Z',
                pincode: 24534,
                shipping_id: 1,
            },
            {
                first_name: 'Brook',
                last_name: 'Norris',
                phone: '9714056096',
                last_update: '2021-12-01T07:06:29.449Z',
                pincode: 55113,
                shipping_id: 1,
            },
        ];
    }

    1014() { // DELETE > (COMMON:6)
        return [
            {
                first_name: 'Walker',
                last_name: 'Roslyn1789',
                phone: '9940718457',
                last_update: '2021-09-11T19:44:10.849Z',
                pincode: 10449,
                shipping_id: 42142,
            },
            {
                first_name: 'Gia',
                last_name: 'Roslyn1789',
                phone: '9059911071',
                last_update: '2021-09-11T09:46:05.473Z',
                pincode: 97324,
                shipping_id: 84021,
            },
        ];
    }

    1015() { // QUERY > (COMMON:6)
        return {
            select: 'owner_id',
            deep: [
                {
                    s_key: 'owner_id',
                    t_instance: '',
                    t_db: '',
                    t_col: 'customers',
                    t_key: 'customer_id',
                    select: 'customer_id',
                },
                {
                    s_key: 'owner_id.customer_id',
                    t_instance: '',
                    t_db: '',
                    t_col: 'products',
                    t_key: 'owner_id',
                    select: 'owner_id',
                },
                {
                    s_key: 'owner_id.customer_id.owner_id',
                    t_instance: '',
                    t_db: '',
                    t_col: 'customers',
                    t_key: 'customer_id',
                    select: 'customer_id',
                },
                {
                    s_key: 'owner_id.customer_id.owner_id.customer_id',
                    t_instance: '',
                    t_db: '',
                    t_col: 'products',
                    t_key: 'owner_id',
                    select: 'owner_id',
                },
            ],
        };
    }

    1016() { // QUERY > (COMMON:7)
        return {
            deep: [
                {
                    s_key: 'owner_id',
                    t_instance: '',
                    t_db: '',
                    t_col: 'customers',
                    t_key: 'customer_id',
                    deep: [
                        {
                            s_key: 'customer_id',
                            t_instance: '',
                            t_db: '',
                            t_col: 'products',
                            t_key: 'owner_id',
                            select: 'owner_id',
                            deep: [
                                {
                                    s_key: 'owner_id',
                                    t_instance: '',
                                    t_db: '',
                                    t_col: 'customers',
                                    t_key: 'customer_id',
                                    select: 'customer_id',
                                },
                            ],
                        },
                    ],
                },
            ],
        };
    }

    1017() { // QUERY > (COMMON:8)
        return {
            deep: [
                {
                    s_key: 'price',
                    t_instance: '',
                    t_db: '',
                    t_col: 'orders',
                    t_key: 'total',
                    select: 'pincode',
                    deep: [
                        {
                            s_key: 'shipping_id',
                            t_instance: '',
                            t_db: '',
                            t_col: 'customers',
                            t_key: 'shipping_id',
                            select: 'phone,pincode',
                        },
                        {
                            s_key: 'shipping_id.pincode',
                            t_instance: '',
                            t_db: '',
                            t_col: 'orders',
                            t_key: 'pincode',
                        },
                    ],
                },
            ],
        };
    }

    1018() { // QUERY > (COMMON:39)
        return {
            find: {},
            deep: [
                {
                    s_key: 'customer_id',
                    t_col: 'products',
                    t_key: 'owner_id',
                    deep: [
                        {
                            s_key: 'owner_id',
                            t_col: 'orders',
                            t_key: 'customer_id',
                        },
                    ],
                },
            ],
        };
    }

    1019() { // QUERY > (COMMON:40)
        return {
            find: {},
            deep: [
                {
                    s_key: 'customer_id',
                    t_col: 'products',
                    t_key: 'owner_id',
                    deep: [
                        {
                            s_key: 'owner_id',
                            t_col: 'orders',
                            t_key: 'customer_id',
                            deep: [
                                {
                                    s_key: 'total',
                                    t_col: 'products',
                                    t_key: 'price',
                                    select: 'price',
                                },
                            ],
                        },
                    ],
                },
            ],
        };
    }

    1020() { // ALL_BY_STREAM > (COMMON:8)
        return [{
            first_name: 'JAMES',
            last_name: 'BOND',
            phone: 5555555,
            pincode: 989898,
            shipping_id: 2,
            last_update: '2006-02-15T04:34:00.000Z',
        }, {
            first_name: 'JAMES2',
            last_name: 'BOND2',
            phone: 6666666,
            pincode: 787878,
            shipping_id: 2,
            last_update: '2006-02-14T04:35:00.000Z',
        }];
    }

    1021() { // QUERY_FOR_DELETE_DATA > (COMMON:3) (COMMON:12)
        return [
            {
                first_name: 'Jocelyn',
                last_name: 'Haleigh',
                phone: '9471031136',
                last_update: '2021-08-23T22:22:44.507Z',
                pincode: 29785,
                shipping_id: 2,
            },
            {
                first_name: 'Providenci',
                last_name: 'Amber',
                phone: '9768266418',
                last_update: '2021-08-23T17:40:01.195Z',
                pincode: 71610,
                shipping_id: 3,
            },
            {
                first_name: 'Evalyn',
                last_name: 'Grace',
                phone: '9801553251',
                last_update: '2021-08-24T04:28:00.057Z',
                pincode: 19741,
                shipping_id: 9,
            },
            {
                first_name: 'Lilly',
                last_name: 'Augusta',
                phone: '9801553851',
                last_update: '2021-08-24T04:40:11.493Z',
                pincode: 18194,
                shipping_id: 6,
            },
        ];
    }

    1024() { // ARRAY_OPERATIONS_TEST > (COMMON:102)
        return S.resolveJson5('test/data/mongodb/array_operations_tests.json5');
    }

    1025() { // MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (NEGATIVE_TESTING:4)
        return [
            {
                first_name: 'Hosea',
                last_name: 'Leon',
                phone: '9571481410',
                pincode: 787878,
                shipping_id: 8,
                last_update: '2021-06-06T09:07:21.373Z',
            },
            {
                first_name: 'Jack',
                last_name2: 'Guadalupe',
                phone2: '9889574414',
                pincode: 787878,
                shipping_id: 8,
                last_update: '2021-06-06T12:22:10.107Z',
            },
        ];
    }

    1026() { // MASTER_SAVE_UPDATE_SINGLE_MULTIPLE > (NEGATIVE_TESTING:10)
        return [
            {
                last_name: 'Esteban',
                phone: '9180465243',
                last_update: '2021-08-05T15:37:53.846Z',
                pincode: 25242,
                shipping_id: 36771,
            },
            {
                first_name: 'Alice',
                phone: '9422705154',
                last_update: '2021-08-06T03:17:43.944Z',
                pincode: 70853,
                shipping_id: 57934,
            },
        ];
    }

    1027() { // CUSTOM_APIS > (COMMON:3)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'test_custom_apis',
                    label: 'tca',
                    path: '/tcas',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: "import * as T from 'types';\nimport * as moment from 'moment';\n\nasync function main(g:T.IAMGlobal) {\n    let dbopt1 = await g.sys.db.saveSingleOrMultiple({\n        instance: 'mongodb',\n        database: 'inventory',\n        collection: 'customers',\n        saveData: {\n            \"first_name\": \"Bhv4ewhs\",\n            \"last_name\": \"Jodie\",\n            \"phone\": 903929137,\n            \"last_update\": \"2021-09-23T06:39:45.000Z\",\n            \"pincode\": 47285,\n            \"shipping_id\": 50846\n        }\n\n    });\n    return { hello: 'world', m: moment().toDate(), dbopt1 };\n};\nmodule.exports = main;",
            apiDocs: '[{"insert":"This is document\\n"}]',
        };
    }

    1028() { // CUSTOM_APIS > (COMMON:5)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'test_custom_getbyid',
                    label: 'tcg',
                    path: '/tcg',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: "import * as T from 'types';\nasync function main(g) {\n     let dbopt = await g.sys.db.getById(<any>{\n        instance: 'mongodb',\n        database: 'inventory',\n        collection: 'customers',\n        id: 1,\n        primaryKey: 'customer_id'\n    })\n    return { hello: 'world', dbopt };\n};\nmodule.exports = main;",
            apiDocs: '[{"insert":"This is document\\n"}]',
        };
    }

    1029() { // CUSTOM_APIS > (COMMON:7)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'tc_getAll',
                    label: 'tc_getAll',
                    path: '/tcga',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: "import * as T from 'types';\nimport * as moment from 'moment';\n\nasync function main(g) {\n  let dbopt = await g.sys.db.getAll({\n  instance: 'mongodb',\n  database: 'inventory',\n        collection: 'customers'\n    })\n    return { hello: 'world', m: moment().toDate(), dbopt };\n};\nmodule.exports = main;",
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1030() { // CUSTOM_APIS > (NEGATIVE_TESTING:1)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'cn1',
                    label: 'cn1',
                    path: '/cn1',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: "import * as T from 'types';\n"
                + 'async function main(g) {\n'
                + '    let dbopt = await g.sys.db.saveSingleOrMultiple({\n'
                + "        instance:'mongodb11465465',\n"
                + "        database: 'inventory',\n"
                + "        collection: 'customers',\n"
                + '        saveData: {\n'
                + '            "first_name": "BOB Marley"\n'
                + '        }\n'
                + '    });\n'
                + "    return { hello: 'world', dbopt };\n"
                + '};\n'
                + 'module.exports = main;',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1031() { // CUSTOM_APIS > (NEGATIVE_TESTING:3)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'cn2',
                    label: 'cn2',
                    path: '/cn2',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: "import * as T from 'types';\n"
                + 'async function main(g) {\n'
                + '    let dbopt = await g.sys.db.saveSingleOrMultiple({\n'
                + "        instance:'mongodb',\n"
                + "        database: 'inven234',\n"
                + "        collection: 'customers',\n"
                + '        saveData: {\n'
                + '            "first_name": "BOB Marley"\n'
                + '        }\n'
                + '    });\n'
                + "    return { hello: 'world', dbopt };\n"
                + '};\n'
                + 'module.exports = main;',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1032() { // CUSTOM_APIS > (NEGATIVE_TESTING:5)
        return {
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'cn3',
                    label: 'cn3',
                    path: '/cn3',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g) {
                    let dbopt = await g.sys.db.saveSingleOrMultiple({
                        instance:'mongodb',
                        database: 'inventory',
                        collection: 'customers',
                        saveData: {
                            "first_name": "Bhavesh",
                            "last_name": "Jodie",
                            "phone": 903929232213137,
                            "last_update": "2021-09-23T06:39:45.000Z",
                            "pincode": 47285,
                            "shipping_id": 50846
                        },
                        headers:{
                            "x-am-authorization":"xyz"
                        }
                    });
                    return { hello: 'world', dbopt };
                };
                module.exports = main;`,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1033() { // CUSTOM_APIS > (COMMON:9)
        return <ICustomApi_P>{
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'test_custom_9',
                    label: 'tc9',
                    path: '/tc9',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            function sleep(time: number) {
                return new Promise((resolve) => {
                    setTimeout(() => {
                        resolve({ hello: 'world' });
                    }, time);
                });
            }
            async function main(g: T.IAMGlobal) {
                return await sleep(1500);
            };
            module.exports = main;`,
        };
    }

    1034() { // CUSTOM_APIS > (COMMON:11)
        return <ICustomApi_P>{
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'test_custom_11',
                    label: 'tc11',
                    path: '/tc11',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g) {
                           let getgen = await g.sys.db.gen.getAllGen({
                                   "instance":"mongodb",
                                    "database":"inventory",
                                    "collection":"customers"
                           });
                           return { getgen };
                        };
                        module.exports = main;`,
        };
    }

    1037() { // 22_UTILITY > (COMMON:2)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'ca1',
                    label: 'ca1',
                    path: '/ca1',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],

                };
                module.exports = main;
                `,
            functionCode: `
                import * as uClass from 'utils/OneeUtility';
                import * as T from 'types';
                async function main(g:T.IAMGlobal) {
                    let result = uClass.add(10,20);
                    return { hello: 'world', result };
                };
                module.exports = main;
            `,
        };
    }

    1040() { // 19_CUSTOM_APIS > (COMMON:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'token',
                    label: 'token',
                    path: '/token',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let tokenUser = await g.sys.system.getToken({
                    u: "testApiUser", p: "12345"
                });
                let dbcall = await g.sys.db.saveSingleOrMultiple({
                    instance: 'mysql_8',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "first_name": "BOB Marley",
                        "customer_id": 2345,
                        "last_name": "kadiya",
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "phone": 245345345,
                        "pincode": 345444
                    },
                    headers: { "x-am-authorization": tokenUser.token }
                }); return { hello: 'world', dbcall };
            }; module.exports = main;`,
        };
    }

    1041() { // 19_CUSTOM_APIS > (COMMON:16)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'reset_cache',
                    label: 'reset_cache',
                    path: '/reset_cache',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let dbCachereset = await g.sys.cache.resetCacheDB({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers"
                });
                let customApiReset = await g.sys.cache.resetCacheCustomApis("token");
                let systemApiReset = await g.sys.cache.resetCacheSystemApis("Encrypt data");
                return {dbCachereset,customApiReset,systemApiReset};
            };
            module.exports = main;
            `,
        };
    }

    1042() { // 19_CUSTOM_APIS > (COMMON:23)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'external',
                    label: 'external',
                    path: '/external',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let token = await g.sys.system.getToken({
                    u: "testApiUser",
                    p: "12345"
                });
                let respp = await g.sys.system.callExternalApi({
                    url: '$url_here',
                    method: 'POST',
                    headers: {'x-am-authorization': token.token}
                });return { respp };
            };module.exports = main;`,
        };
    }

    1043() { // 19_CUSTOM_APIS > (COMMON:23)
        return {
            select: 'customer_id, product_id',
            deep: [
                {
                    s_key: 'customer_id',
                    t_key: 'customer_id',
                    t_col: 'customers',
                    isMultiple: true,
                    select: 'first_name, customer_id',
                    find: {
                        first_name: {
                            $in: ['NICK'],
                        },
                    },
                },
                {
                    s_key: 'product_id',
                    t_key: 'id',
                    t_col: 'products',
                    isMultiple: true,
                    select: 'name, id',
                },
            ],
        };
    }

    1044() { // 14_CALL_EXTERNAL_API > (MONGODB:2)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'timeout',
                    label: 'timeout',
                    path: '/timeout',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    await new Promise(resolve => setTimeout(resolve, 2000));
                    return { hello: 'world' };
                };
                module.exports = main;`,
        };
    }

    1045() { // 19_CUSTOM_APIS > (COMMON:25)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'multi',
                    label: 'multi',
                    path: '/multi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let multiExternal = await g.sys.system.callExternalApi([
                {url: "http://host.docker.internal:48246/ping"},
                {url: "http://host.docker.internal:48246/ping"}]);
                return {multiExternal };
            };
            module.exports = main;`,
        };
    }

    1046() { // 20_SYSTEM_APIS > (COMMON:7)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'sysEx',
                    label: 'sysEx',
                    path: '/sysEx',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.GET,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main() {return{ hello: 'world' };};
            module.exports = main;`,
        };
    }

    1047() { // 19_CUSTOM_APIS > (COMMON:27)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'redisTest',
                    label: 'redisTest',
                    path: '/redisTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g) {
                let setRedis = await g.sys.cache.setKey("name","Bhavesh");
                let getRedis = await g.sys.cache.getKey("name");
                return{ redis:getRedis };
            };
            module.exports = main;`,
        };
    }

    1048() { // 19_CUSTOM_APIS > (COMMON:29)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'redisTTL',
                    label: 'redisTTL',
                    path: '/redisTTL',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            let getRedis = '';
            function sleep(time: number,g) {
                return new Promise((resolve) => {
                    setTimeout(async() => {
                        getRedis = await g.sys.cache.getKey("name");
                        resolve({ hello: 'world', redis: getRedis });
                    }, time);
                });
            }
            async function main(g: T.IAMGlobal) {
                await g.sys.cache.setKey("name", "Bhavesh", 1); //The key is valid till 1 second
                return await sleep(1500,g); // we hit api after 1.5 seconds
            };
            module.exports = main;`,
        };
    }

    1049() { // 19_CUSTOM_APIS > (COMMON:31)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeKey',
                    label: 'removeKey',
                    path: '/removeKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let re = await g.sys.cache.removeKey("name");
                return { removeKey: re };
            };
            module.exports = main;`,
        };
    }

    1050() { // 22_UTILITY > (COMMON:8)
        return {
            name: 'VersionCheck',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: `
            class VersionCheck {
                add(x: number, y: number) {
                    return x + y;
                }
                multi(x: number, y: number) {
                    console.log('multi method call 3');
                    return x * y;
                }
            }
            let temp = new VersionCheck();
            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `
                    class VersionCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheck();
                    export = temp;
                    `,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: `
                    class VersionCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheck();
                    export = temp;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: `
                    class VersionCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheck();
                    export = temp;
                    `,
                },
            ],
        };
    }

    1051() { // 22_UTILITY > (COMMON:9)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'versionActive',
                    label: 'versionActive',
                    path: '/versionActive',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `import * as T from 'types';
                           async function main(g:T.IAMGlobal) {
                               return "Dev";
                           };
                           module.exports = main;`,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `import * as T from 'types';
                                   async function main(g:T.IAMGlobal) {
                                       return "Original";
                                   };
                                   module.exports = main;`,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: `import * as T from 'types';
                                   async function main(g:T.IAMGlobal) {
                                       return "1.0.0"
                                   };
                                   module.exports = main;`,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: `import * as T from 'types';
                                   async function main(g:T.IAMGlobal) {
                                       return "1.0.1";
                                   };
                                   module.exports = main;`,
                },
            ],
        };
    }

    1053() { // 22_UTILITY > (COMMON:15)  save scheduler with versions
        return {
            name: 'sch_1',
            label: 'sch_1',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/5 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            schedulerCode: `import * as T from 'types';
                              async function main(g:T.IAMGlobal) {
                                  return { hello: 'world' };
                              };
                              module.exports = main;`,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `import * as T from 'types';
                                             async function main(g:T.IAMGlobal) {
                                                 return { hello: 'world' };
                                             };
                                             module.exports = main;`,
                    isActive: false,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `import * as T from 'types';
                                             async function main(g:T.IAMGlobal) {
                                                 return { hello: 'world' };
                                             };
                                             module.exports = main;`,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: true,
                    apiCodeStr: `import * as T from 'types';
                                             async function main(g:T.IAMGlobal) {
                                                 return { hello: 'world' };
                                             };
                                             module.exports = main;`,
                },
            ],
        };
    }

    1055() { // 19_CUSTOM_APIS > (COMMON:33)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'queryExecute',
                    label: 'queryExecute',
                    path: '/queryExecute',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let myquery = await g.sys.system.executeQuery({
                    instance: "mysql_8",
                    query: "select * from inventory.orders"
                });
                return { myquery };
            };
            module.exports = main;`,
        };
    }

    1056() { // 19_CUSTOM_APIS > (COMMON:18)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                                    import * as T from 'types';
                                    let main: T.IInstanceApiSettingsTypes = {
                                        enableCaching: true,
                                        amCanUseQueryApi: false,
                                        apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                    };
                                    module.exports = main;`,
            user: '',
        };
    }

    1057() { // 19_CUSTOM_APIS > (COMMON:35)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'tableMeta',
                    label: 'tableMeta',
                    path: '/tableMeta',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let myquery = await g.sys.system.getTableMeta({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers"
                })
                return { myquery };
            };
            module.exports = main;`,
        };
    }

    1058() { // 19_CUSTOM_APIS > (COMMON:37)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'aggre',
                    label: 'aggre',
                    path: '/aggre',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let aggre = await g.sys.db.aggregate({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    aggregateQuery: [{"$match": {"first_name": "JENNIFER"}}]
                })
                return { aggre };
            };
            module.exports = main;`,
        };
    }

    1059() { // 19_CUSTOM_APIS > (COMMON:39)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'dist',
                    label: 'dist',
                    path: '/dist',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let distValue = await g.sys.db.distinct({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    distinctField: "pincode",
                    order: 'desc'
                })
                return { distValue };
            };
            module.exports = main;`,
        };
    }

    1061() { // 19_CUSTOM_APIS > (COMMON:43)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'getAllByStreamMethod',
                    label: 'getAllByStreamMethod',
                    path: '/getAllByStreamMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let arr = [];
                await g.sys.db.getAllByStream({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers"
                }, (obj) => {
                    arr.push(obj);
                })
                return { arr };
            };
            module.exports = main;`,
        };
    }

    1062() { // 19_CUSTOM_APIS > (COMMON:45)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'getByIdMethod',
                    label: 'getByIdMethod',
                    path: '/getByIdMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.getById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    id: 100050,
                    primaryKey: 'pincode'
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1063() { // 19_CUSTOM_APIS > (COMMON:47)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'queryMethod',
                    label: 'queryMethod',
                    path: '/queryMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.query({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "pincode": 100050
                    },
                    limit: 1,
                    select: "first_name, last_name, pincode",
                    deep: [{
                        s_key: "customer_id",
                        t_key: "owner_id",
                        t_col: "products",
                        select: "name, owner_id"
                    }]
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1064() { // 19_CUSTOM_APIS > (COMMON:49)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'saveSingleOrMultipleMethod',
                    label: 'saveSingleOrMultipleMethod',
                    path: '/saveSingleOrMultipleMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let tokenUser = await g.sys.system.getToken({
                    u: "testApiUser", p: "12345"
                });
                let dbcall = await g.sys.db.saveSingleOrMultiple({
                    instance: 'mysql_8',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "first_name": "INK",
                        "customer_id": 9876,
                        "last_name": "kadiya",
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "phone": 245345345,
                        "pincode": 345444
                    },
                    headers: { "x-am-authorization": tokenUser.token }
                }); return { dbcall };
            }; module.exports = main;`,
        };
    }

    1065() { // 19_CUSTOM_APIS > (COMMON:51)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeByIdMethod',
                    label: 'removeByIdMethod',
                    path: '/removeByIdMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.removeById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    id: 9876,
                    primaryKey: "customer_id"
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1066() { // 19_CUSTOM_APIS > (COMMON:17)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'customers',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                    import * as T from 'types';
                    let main: T.IInstanceApiSettingsTypes = {
                        enableCaching: true,
                        amCanUseQueryApi: false,
                        apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    };
                    module.exports = main;
            `,
            user: '5d1b71821198582538bd1986',
        };
    }

    1067() { // 19_CUSTOM_APIS > (COMMON:53)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'masterSaveMethod',
                    label: 'masterSaveMethod',
                    path: '/masterSaveMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.masterSave({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    saveData: {
                        "customer_id": 565,
                        "first_name": "JAMES",
                        "last_name": "WAGHELA",
                        "phone": 454500000,
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "pincode": 111111,
                        "shipping_id": 2
                    }
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1068() { // 19_CUSTOM_APIS > (COMMON:55)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeByQueryMethod',
                    label: 'removeByQueryMethod',
                    path: '/removeByQueryMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.removeByQuery({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "customer_id": 565
                    }
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1069() { // 19_CUSTOM_APIS > (COMMON:57)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'updateByIdMethod',
                    label: 'updateByIdMethod',
                    path: '/updateByIdMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let addValue = await g.sys.db.masterSave({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    saveData: {
                        "id": 1008,
                        "state_id": 201,
                        "city_name": "AHMEDABAD"
                    }
                });
                let updateValue = await g.sys.db.updateById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    id: 1008,
                    primaryKey: "id",
                    updateData: {
                        "id": 1008,
                        "state_id": 201,
                        "city_name": "JAMESNAGAR"
                    }
                });
                let getBy = await g.sys.db.getById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    id: 1008
                });
                let removeAbove = await g.sys.db.removeById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    id: 1008
                });
                let getDel = await g.sys.db.getById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    id: 1008
                });
                return { addValue,updateValue,getBy,removeAbove,getDel };
            };
            module.exports = main;`,
        };
    }

    1070() { // 19_CUSTOM_APIS > (COMMON:59)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'queryByStreamMethod',
                    label: 'queryByStreamMethod',
                    path: '/queryByStreamMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let arr = [];
                await g.sys.db.queryByStream({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "pincode": 100050
                    },
                    limit: 2,
                    select: "pincode, first_name, last_name"
                }, (obj) => {
                    arr.push(obj);
                })
                return { arr };
            };
            module.exports = main;`,
        };
    }

    1071() { // 19_CUSTOM_APIS > (COMMON:61)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'updateManyMethod',
                    label: 'updateManyMethod',
                    path: '/updateManyMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let addValue = await g.sys.db.saveSingleOrMultiple({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    saveData: [{
                        "id": 1018,
                        "state_id": 201,
                        "city_name": "AHMEDABAD"
                    },{
                        "id": 1019,
                        "state_id": 202,
                        "city_name": "SURAT"
                    }]
                });
                let updateValue = await g.sys.db.updateMany({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "id": {
                            "$in": [1018,1019]
                        }
                    },
                    updateData: {
                        "city_name": "LONDON"
                    }
                });
                let removeAbove = await g.sys.db.removeByQuery({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "city_name": "LONDON"
                    }
                });
                let getDel = await g.sys.db.query({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "city_name": "LONDON"
                    }
                });
                return { addValue, updateValue, removeAbove, getDel };
            };
            module.exports = main;`,
        };
    }

    1072() { // 19_CUSTOM_APIS > (COMMON:63)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'replaceByIdMethod',
                    label: 'replaceByIdMethod',
                    path: '/replaceByIdMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let addValue = await g.sys.db.saveSingleOrMultiple({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    saveData: {
                        "customer_id": 5588,
                        "first_name": "abc",
                        "last_name": "kadiya",
                        "phone": 245345345000,
                        "last_update": "2006-02-14T23:04:00.000Z",
                        "pincode": 45855,
                        "shipping_id": 1
                    }
                });
                let replaceValue = await g.sys.db.replaceById({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    id: 45855,
                    primaryKey: "pincode",
                    updateData: {
                        "customer_id": 5588,
                        "first_name": "XYZ",
                        "last_name": "kadiya",
                        "phone": 24534534500,
                        "last_update": "2006-02-14T23:04:00.000Z",
                        "pincode": 123456,
                        "shipping_id": 1
                    }
                });
                let removeAbove = await g.sys.db.removeById({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    id: 5588,
                    primaryKey: "customer_id"
                });
                let getDel = await g.sys.db.query({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "customer_id": "5588"
                    }
                });

                return { addValue,replaceValue,removeAbove,getDel };
            };
            module.exports = main;`,
        };
    }

    1073() { // 26_SYS_DB_GEN_METHODS > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genAggregateMethod',
                    label: 'genAggregateMethod',
                    path: '/genAggregateMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let aggre = await g.sys.db.gen.aggregateGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    aggregateQuery: [{"$match": {"first_name": "JENNIFER"}}]
                })
                return { aggre };
            };
            module.exports = main;`,
        };
    }

    1074() { // 26_SYS_DB_GEN_METHODS > (COMMON:3)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genDistinctMethod',
                    label: 'genDistinctMethod',
                    path: '/genDistinctMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let distValue = await g.sys.db.gen.distinctGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    distinctField: "pincode",
                    order: 'desc'
                })
                return { distValue };
            };
            module.exports = main;`,
        };
    }

    1075() { // 26_SYS_DB_GEN_METHODS > (COMMON:5)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genGetAllMethod',
                    label: 'genGetAllMethod',
                    path: '/genGetAllMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let distValue = await g.sys.db.gen.getAllGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers"
                })
                return { distValue };
            };
            module.exports = main;`,
        };
    }

    1076() { // 26_SYS_DB_GEN_METHODS > (COMMON:7)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genGetAllByStreamMethod',
                    label: 'genGetAllByStreamMethod',
                    path: '/genGetAllByStreamMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let arr = [];
                await g.sys.db.gen.getAllByStreamGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers"
                }, (obj) => {
                    arr.push(obj);
                })
                return { arr };
            };
            module.exports = main;`,
        };
    }

    1077() { // 26_SYS_DB_GEN_METHODS > (COMMON:9)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genGetByIdMethod',
                    label: 'genGetByIdMethod',
                    path: '/genGetByIdMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.getByIdGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    id: 100050,
                    primaryKey: 'pincode'
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1078() { // 26_SYS_DB_GEN_METHODS > (COMMON:11)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genQueryMethod',
                    label: 'genQueryMethod',
                    path: '/genQueryMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.queryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "pincode": 100050
                    },
                    limit: 1,
                    select: "first_name, last_name, pincode",
                    deep: [{
                        s_key: "customer_id",
                        t_key: "owner_id",
                        t_col: "products",
                        select: "name, owner_id"
                    }]
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1079() { // 26_SYS_DB_GEN_METHODS > (COMMON:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genSaveSingleOrMultipleMethod',
                    label: 'genSaveSingleOrMultipleMethod',
                    path: '/genSaveSingleOrMultipleMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let tokenUser = await g.sys.system.getToken({
                    u: "testApiUser", p: "12345"
                });
                let dbcall = await g.sys.db.gen.saveSingleOrMultipleGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "first_name": "INK",
                        "customer_id": 9876,
                        "last_name": "kadiya",
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "phone": 245345345,
                        "pincode": 345444
                    },
                    headers: { "x-am-authorization": tokenUser.token }
                }); return { dbcall };
            }; module.exports = main;`,
        };
    }

    1081() { // 26_SYS_DB_GEN_METHODS > (COMMON:17)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genMasterSaveMethod',
                    label: 'genMasterSaveMethod',
                    path: '/genMasterSaveMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.masterSaveGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    saveData: {
                        "customer_id": 565,
                        "first_name": "JAMES",
                        "last_name": "WAGHELA",
                        "phone": 1120304056,
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "pincode": 111111,
                        "shipping_id": 2
                    }
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1082() { // 26_SYS_DB_GEN_METHODS > (COMMON:19)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genRemoveByQueryMethod',
                    label: 'genRemoveByQueryMethod',
                    path: '/genRemoveByQueryMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.removeByQueryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "customer_id": 565
                    },
                    returnData: true
                });
                return { getValue };
            };
            module.exports = main;`,
        };
    }

    1085() { // 26_SYS_DB_GEN_METHODS > (COMMON:25)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genUpdateManyMethod',
                    label: 'genUpdateManyMethod',
                    path: '/genUpdateManyMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let addValue = await g.sys.db.gen.saveSingleOrMultipleGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "cities",
                    saveData: [{
                        "id": 1018,
                        "state_id": 201,
                        "city_name": "AHMEDABAD"
                    },{
                        "id": 1019,
                        "state_id": 202,
                        "city_name": "SURAT"
                    }]
                });
                let updateValue = await g.sys.db.gen.updateManyGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "id": {
                            "$in": [1018,1019]
                        }
                    },
                    updateData: {
                        "city_name": "LONDON"
                    }
                });
                let removeAbove = await g.sys.db.gen.removeByQueryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "city_name": "LONDON"
                    }
                });
                let getDel = await g.sys.db.gen.queryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "cities",
                    find: {
                        "city_name": "LONDON"
                    }
                });
                return { addValue, updateValue, removeAbove, getDel };
            };
            module.exports = main;`,
        };
    }

    1086() { // 26_SYS_DB_GEN_METHODS > (COMMON:27)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genReplaceByIdMethod',
                    label: 'genReplaceByIdMethod',
                    path: '/genReplaceByIdMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let addValue = await g.sys.db.gen.saveSingleOrMultipleGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    saveData: {
                        "customer_id": 5588,
                        "first_name": "abc",
                        "last_name": "kadiya",
                        "phone": 245345345,
                        "last_update": "2006-02-14T23:04:00.000Z",
                        "pincode": 45855,
                        "shipping_id": 1
                    }
                });
                let replaceValue = await g.sys.db.gen.replaceByIdGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    id: 45855,
                    primaryKey: "pincode",
                    updateData: {
                        "customer_id": 5588,
                        "first_name": "XYZ",
                        "last_name": "kadiya",
                        "phone": 245345345,
                        "last_update": "2006-02-14T23:04:00.000Z",
                        "pincode": 123456,
                        "shipping_id": 1
                    }
                });
                let removeAbove = await g.sys.db.gen.removeByIdGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    id: 5588,
                    primaryKey: "customer_id"
                });
                let getDel = await g.sys.db.gen.queryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "customer_id": "5588"
                    }
                });

                return { addValue,replaceValue,removeAbove,getDel };
            };
            module.exports = main;`,
        };
    }

    1087() { // CUSTOM_APIS > (COMMON:65)
        return <ICustomApi_P>{
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'ct2',
                    label: 'ct2',
                    path: '/ct2',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            function sleep(time: number) {
                return new Promise((resolve) => {
                    setTimeout(() => {
                        resolve({ hello: 'world' });
                    }, time);
                });
            }
            async function main(g: T.IAMGlobal) {
                return await sleep(1000);
            };
            module.exports = main;`,
        };
    }

    1088() { // 19_CUSTOM_APIS > (COMMON:66)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'etas',
                    label: 'etas',
                    path: '/etas',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let token = await g.sys.system.getToken({
                    u: "testApiUser",
                    p: "12345"
                });
                let multiExternal = await g.sys.system.callExternalApi([
                    {
                        url: "$url_here1",
                        method: 'POST',
                        body: {},
                        headers: { 'x-am-authorization': token.token }
                    },
                    {
                        type: 'sequential',
                        data: [
                            {
                                url: "$url_here2",
                                method: 'POST',
                                body: {},
                                headers: { 'x-am-authorization': token.token }
                            },
                            {
                                url: "$url_here3",
                                method: 'POST',
                                body: {},
                                headers: { 'x-am-authorization': token.token }
                            }
                        ]
                    },
                    {
                        type: 'parallel',
                        data: [
                            {
                                url: "$url_here4",
                                method: 'POST',
                                body: {},
                                headers: { 'x-am-authorization': token.token }
                            },
                            {
                                url: "$url_here5",
                                method: 'POST',
                                body: {},
                                headers: { 'x-am-authorization': token.token }
                            }
                        ]
                    }
                ]);
                return { multiExternal };
            };
            module.exports = main;`,
        };
    }

    1089() { // 20_SYSTEM_APIS > (COMMON:18)
        return {
            instanceName: '',
            databaseName: 'inventory',
            collectionName: 'products',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                                    import * as T from 'types';
                                    let main: T.IInstanceApiSettingsTypes = {
                                        enableCaching: true,
                                        amCanUseQueryApi: false,
                                        apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                    };
                                    module.exports = main;`,
            user: '5d1b71821198582538bd1986',
        };
    }

    1090() { // 20_SYSTEM_APIS > (COMMON:21)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'enableCachingMethod',
                    label: 'enableCachingMethod',
                    path: '/enableCachingMethod',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;`,
        };
    }

    1091() { // 20_SYSTEM_APIS > (COMMON:24)
        return {
            user: '5d1b71821198582538bd1986',
            sysApiSettingCode: `
                    import * as T from 'types';
                    let main: T.ISystemApiSettingsTypes = {
                        enableCaching: true,
                        requestMethod: T.ERequestMethod.POST,
                        apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                        authProviders: [],
                    };
                    module.exports = main;
            `,
            apiId: 'GET_SECRET',
        };
    }

    1092() { // 20_SYSTEM_APIS > (COMMON:28)
        return {
            name: 'VersionCheckMethodSystemApi',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: `
            class VersionCheckMethodSystemApi {
                add(x: number, y: number) {
                    return x + y;
                }
                multi(x: number, y: number) {
                    console.log('multi method call 3');
                    return x * y;
                }
            }
            let temp = new VersionCheckMethodSystemApi();
            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `
                    class VersionCheckMethodSystemApi {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheckMethodSystemApi();
                    export = temp;
                    `,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: `
                    class VersionCheckMethodSystemApi {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheckMethodSystemApi();
                    export = temp;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: `
                    class VersionCheckMethodSystemApi {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionCheckMethodSystemApi();
                    export = temp;
                    `,
                },
            ],
        };
    }

    1093() { // 20_SYSTEM_APIS > (COMMON:31)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'versionCustomApiMethod',
                    label: 'versionCustomApiMethod',
                    path: '/versionCustomApiMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;
            `,
            versions: [
                {
                    isActive: false,
                    _id: '62309968cb26a83654194f53',
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'world' };
                    };
                    module.exports = main;
                    `,
                    name: 'Original',
                    version: '-1',
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'Earth' };
                    };
                    module.exports = main;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: true,
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'world' };
                    };
                    module.exports = main;
                    `,
                },
            ],
        };
    }

    1094() { // 20_SYSTEM_APIS > (COMMON:34)
        return {
            name: 'versionControlScheduler',
            label: 'versionControlScheduler',
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/5 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            schedulerCode: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
            isActive: true,
            isRunning: false,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    isActive: false,
                    _id: '625508410f8a0fab5a6eb4ff',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                },
            ],
            user: '5d1b71821198582538bd1986',
            active: true,
        };
    }

    1095() { // 19_CUSTOM_APIS > (COMMON:68)
        return <ICustomApi_P>{
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'reqBodyMethod',
                    label: 'reqBodyMethod',
                    path: '/reqBodyMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let responseValue = [];
                if (g.req.body && g.req.body.collectionName == 'customers') {
                    responseValue = await g.sys.db.getAll({
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "customers"
                    });
                } else if (g.req.body && g.req.body.collectionName == 'products') {
                    responseValue = await g.sys.db.getAll({
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products"
                    });
                } else {
                    responseValue = "Please provide valid collectionName in the body."
                }
                return { responseValue };
            };
            module.exports = main;`,
        };
    }

    1096() { // 19_CUSTOM_APIS > (COMMON:68)
        return <ICustomApi_P>{
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'reqQueryMethod',
                    label: 'reqQueryMethod',
                    path: '/reqQueryMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let responseValue = [];
                if ((parseInt(g.req.query.price)) >= 80000) {
                    responseValue = await g.sys.db.getAll({
                        instance: "mysql_8",
                        database: "inventory",
                        collection: "products",
                        queryParams: {
                            find: {
                                "price": {
                                    "$gte": 80000
                                }
                            },
                            select: "price,name"
                        }
                    });
                } else {
                    responseValue = "Please provide valid query."
                }
                return { responseValue };
            };
            module.exports = main;`,
        };
    }

    1097() { // 20_SYSTEM_APIS > (NEGATIVE_TESTING:38)  // save utility class
        return {
            name: 'VersionActivationCheck',
            user: '5d1b71821198582538bd1986',
            folderPath: 'utils/',
            utilityClassCode: `
            class VersionActivationCheck {
                add(x: number, y: number) {
                    return x + y;
                }
                multi(x: number, y: number) {
                    console.log('multi method call 3');
                    return x * y;
                }
            }
            let temp = new VersionActivationCheck();
            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `
                    class VersionActivationCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionActivationCheck();
                    export = temp;
                    `,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: `
                    class VersionActivationCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionActivationCheck();
                    export = temp;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: `
                    class VersionActivationCheck {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            console.log('multi method call 3');
                            return x * y;
                        }
                    }
                    let temp = new VersionActivationCheck();
                    export = temp;
                    `,
                },
            ],
        };
    }

    1098() { // 20_SYSTEM_APIS > (NEGATIVE_TESTING:44)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'versionCustomApiNegativeMethod',
                    label: 'versionCustomApiNegativeMethod',
                    path: '/versionCustomApiNegativeMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;
            `,
            versions: [
                {
                    isActive: false,
                    _id: '62309968cb26a83654194f53',
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'world' };
                    };
                    module.exports = main;
                    `,
                    name: 'Original',
                    version: '-1',
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'Earth' };
                    };
                    module.exports = main;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: true,
                    apiCodeStr: `
                    import * as T from 'types';
                    async function main(g:T.IAMGlobal) {
                        return { hello: 'world' };
                    };
                    module.exports = main;
                    `,
                },
            ],
        };
    }

    1099() { // 20_SYSTEM_APIS > (NEGATIVE_TESTING:50)
        return {
            name: 'versionControlNegativeScheduler',
            label: 'versionControlNegativeScheduler',
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/5 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            schedulerCode: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
            isActive: true,
            isRunning: false,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                    isActive: false,
                    _id: '625508410f8a0fab5a6eb4ff',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types';\nasync function main(g:T.IAMGlobal) {\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                },
            ],
            user: '5d1b71821198582538bd1986',
            active: true,
        };
    }

    1100() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:7)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'mainNotDefine',
                    label: 'mainNotDefine',
                    path: '/mainNotDefine',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            module.exports = main;
            `,
        };
    }

    1101() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:9)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'redisGetKeyEmptyString',
                    label: 'redisGetKeyEmptyString',
                    path: '/redisGetKeyEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.getKey("");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1102() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:11)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'redisSetKeyEmptyString',
                    label: 'redisSetKeyEmptyString',
                    path: '/redisSetKeyEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let setValue = await g.sys.cache.setKey("","");
                return {setValue};
            };
            module.exports = main;
            `,
        };
    }

    1103() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'resetCacheCustomApisEmptyString',
                    label: 'resetCacheCustomApisEmptyString',
                    path: '/resetCacheCustomApisEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.resetCacheCustomApis("");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1104() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:15)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'resetCacheDBEmptyString',
                    label: 'resetCacheDBEmptyString',
                    path: '/resetCacheDBEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.resetCacheDB({
                    instance: ""
                });
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1105() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:17)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'resetCacheSystemApisEmptyString',
                    label: 'resetCacheSystemApisEmptyString',
                    path: '/resetCacheSystemApisEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.resetCacheSystemApis("");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1107() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:21)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeKeyEmptyString',
                    label: 'removeKeyEmptyString',
                    path: '/removeKeyEmptyString',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.removeKey("");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1108() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:23)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeKeyWrongKey',
                    label: 'removeKeyWrongKey',
                    path: '/removeKeyWrongKey',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.cache.removeKey("asdf");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1111() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:29)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'sameVariableName',
                    label: 'sameVariableName',
                    path: '/sameVariableName',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.system.decrypt("asdf");
                let getValue = await g.sys.system.decrypt("asdf");
                return {getValue};
            };
            module.exports = main;
            `,
        };
    }

    1112() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:31)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'resetCacheDBWrongInstance',
                    label: 'resetCacheDBWrongInstance',
                    path: '/resetCacheDBWrongInstance',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let dbCachereset = await g.sys.cache.resetCacheDB({
                    instance: "mysql_9",
                    database: "inventory",
                    collection: "customers"
                });
                return { dbCachereset };
            };
            module.exports = main;
            `,
        };
    }

    1113() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:33)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'resetCacheSystemAPIsWrongName',
                    label: 'resetCacheSystemAPIsWrongName',
                    path: '/resetCacheSystemAPIsWrongName',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let dbchar = await g.sys.cache.resetCacheSystemApis("asdf");
                return { dbchar };
            };
            module.exports = main;
            `,
        };
    }

    1114() { // 20_SYSTEM_APIS > (COMMON:44)
        return [
            {
                instance: 'mysql_9',
                database: 'inventory',
                collection: 'customers',
            },
            {
                instance: 'mysql_8',
                database: 'inventory',
                collection: 'customers',
            },
        ];
    }

    1115() { // 20_SYSTEM_APIS > (COMMON:42)
        return [
            {
                name: 'asdf',
            },
            {
                name: 'enableCachingMethod',
            },
        ];
    }

    1116() { // 20_SYSTEM_APIS > (COMMON:43)
        return [
            {
                name: 'asdf',
            },
            {
                name: 'Encrypt data',
            },
        ];
    }

    1121() { // 19_CUSTOM_APIS > (COMMON:72)
        const queryMariadb = 'ALTER TABLE `inventory`.`customers` MODIFY COLUMN `first_name` varchar(205) CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci NOT NULL AFTER `customer_id`';
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'databaseChangeDetection',
                    label: 'databaseChangeDetection',
                    path: '/databaseChangeDetection',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            // language=JS
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {

                let collectionsUrl = "http://host.docker.internal:48246/api/sites/instances/test/get-collections";

                // mysql_8
                let mysql_8AddNewField = await g.sys.system.executeQuery({
                    instance: "mysql_8",
                    query: "ALTER TABLE inventory.customers ADD COLUMN wallet_amount VARCHAR ( 255 ) NULL;"
                });
                let mysql_8CheckForChanges = await g.sys.system.callExternalApi({
                    url: collectionsUrl,
                    method: "POST",
                    body: [{ "instanceName": "${ST.g.instances.mysql_8.name}", "database": "inventory" }],
                    headers: {authorization: "${ST.accessToken}"}
                });
                await g.sys.system.executeQuery({
                    instance: "mysql_8",
                    query: "ALTER TABLE inventory.customers DROP COLUMN wallet_amount"
                });

                // mariadb
                let localhost_mariadbAddNewField = await g.sys.system.executeQuery({
                    instance: "mariadb",
                    query: "${queryMariadb}"
                });
                let localhost_mariadbCheckForChanges = await g.sys.system.callExternalApi({
                    url: collectionsUrl,
                    method: "POST",
                    body: [{ "instanceName": "${ST.g.instances.mariadb.name}", "database": "inventory" }],
                    headers: {authorization: "${ST.accessToken}"}
                })


                return { mysql_8CheckForChanges, localhost_mariadbCheckForChanges };
            };
            module.exports = main;
            `,
        };
    }

    1122() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:35)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeByQueryLimitSkipNotAllow',
                    label: 'removeByQueryLimitSkipNotAllow',
                    path: '/removeByQueryLimitSkipNotAllow',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let resp = await g.sys.db.removeByQuery({
                    instance: "mysql_8",
                    database: "am_shopping",
                    collection: "customers",
                    find: {
                        "customer_id": 23334
                    },
                    limit: 1,
                    skip: 1
                });
                return { resp };
            };
            module.exports = main;
            `,
        };
    }

    1123() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:37)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'removeByQueryNestedFind',
                    label: 'removeByQueryNestedFind',
                    path: '/removeByQueryNestedFind',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                await g.sys.db.saveSingleOrMultiple({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    saveData: {
                        "customer_id": 8844,
                        "first_name": "JIGAR",
                        "last_name": "WAGHELA",
                        "phone": 20001456789,
                        "last_update": "2006-02-14T23:04:00.000Z",
                        "pincode": 111111,
                        "shipping_id": 2
                    }
                });
                await g.sys.db.saveSingleOrMultiple({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    saveData: {
                        "id": 151,
                        "name": "Era",
                        "description": "abc",
                        "image_url": "http://placeimg.com/640/480/cats",
                        "price": 83578,
                        "category_id": 74408,
                        "owner_id": 8844,
                        "created_at": "2021-02-08T14:53:00.000Z",
                        "status": 1
                    }
                });
                let resp = await g.sys.db.removeByQuery({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    find: {
                        "owner_id.customer_id": 8844
                    },
                    returnData: true
                });
                await g.sys.db.removeById({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    id: 8844
                });
                return { resp };
            };
            module.exports = main;
            `,
        };
    }

    1124() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:37)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'arrayOperationsMethod',
                    label: 'arrayOperationsMethod',
                    path: '/arrayOperationsMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let pushTest = await g.sys.db.arrayOperations({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'products',
                    find: {
                        "id": 1
                    },
                    "operations": [
                        {
                            "operation": "push",
                            "path": "attributes.color",
                            "dataToPush": [
                                "YELLOW",
                                "SKY_BLUE"
                            ]
                        }
                    ]
                });
                let pullTest = await g.sys.db.arrayOperations({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'products',
                    find: {
                        "id": 1
                    },
                    "operations": [
                        {
                            "operation": "pullAll",
                            "path": "attributes.color",
                            "dataToPull": [
                                "YELLOW",
                                "SKY_BLUE"
                            ]
                        }
                    ]
                });
                return { pushTest, pullTest };
            };
            module.exports = main;
            `,
        };
    }

    1125() { // 19_CUSTOM_APIS > (COMMON:78)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'countMethod',
                    label: 'countMethod',
                    path: '/countMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.count({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "pincode": 100050
                    }
                })
                return { getValue };
            };
            module.exports = main;
            `,
        };
    }

    1126() { // 19_CUSTOM_APIS > (COMMON:80)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'distinctQueryMethod',
                    label: 'distinctQueryMethod',
                    path: '/distinctQueryMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.distinctQuery({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    distinctField: "category_id",
                    order: "asc",
                    find: {
                        "price": 42187
                    }
                });
                return { getValue };
            };
            module.exports = main;
            `,
        };
    }

    1127() { // 26_SYS_DB_GEN_METHODS > (COMMON:29)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genDistinctQueryMethod',
                    label: 'genDistinctQueryMethod',
                    path: '/genDistinctQueryMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.distinctQueryGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    distinctField: "category_id",
                    order: "asc",
                    find: {
                        "price": 42187
                    }
                });
                return { getValue };
            };
            module.exports = main;
            `,
        };
    }

    1128() { // 26_SYS_DB_GEN_METHODS > (COMMON:31)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genCountMethod',
                    label: 'genCountMethod',
                    path: '/genCountMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = await g.sys.db.gen.countGen({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "customers",
                    find: {
                        "pincode": 100050
                    }
                })
                return { getValue };
            };
            module.exports = main;
            `,
        };
    }

    1129() { // 26_SYS_DB_GEN_METHODS > (COMMON:33)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genArrayOperationsMethod',
                    label: 'genArrayOperationsMethod',
                    path: '/genArrayOperationsMethod',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let pushTest = await g.sys.db.gen.arrayOperationsGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'products',
                    find: {
                        "id": 1
                    },
                    "operations": [
                        {
                            "operation": "push",
                            "path": "attributes.color",
                            "dataToPush": [
                                "YELLOW",
                                "SKY_BLUE"
                            ]
                        }
                    ]
                });
                await new Promise(r => setTimeout(r, 300));
                let pullTest = await g.sys.db.gen.arrayOperationsGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'products',
                    find: {
                        "id": 1
                    },
                    "operations": [
                        {
                            "operation": "pullAll",
                            "path": "attributes.color",
                            "dataToPull": [
                                "YELLOW",
                                "SKY_BLUE"
                            ]
                        }
                    ]
                });
                return { pushTest, pullTest };
            };
            module.exports = main;
            `,
        };
    }

    1130() { // 26_SYS_DB_GEN_METHODS > (COMMON:35)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genRemoveByIdWithMultipleMethods',
                    label: 'genRemoveByIdWithMultipleMethods',
                    path: '/genRemoveByIdWithMultipleMethods',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let setValue = await g.sys.db.gen.saveSingleOrMultipleGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "customer_id": 78899,
                        "first_name": "DHADAK",
                        "last_name": "PATEL",
                        "phone": 6123456789,
                        "last_update": "2006-02-15T04:34:33.827Z",
                        "pincode": 356589,
                        "shipping_id": 3
                    }
                });
                let removeValue = await g.sys.db.gen.removeByIdGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    id: 78899,
                    primaryKey: "customer_id"
                });
                let getValue = await g.sys.db.gen.getByIdGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    id: 78899,
                    primaryKey: "customer_id"
                });
                return { setValue, removeValue, getValue };
            };
            module.exports = main;
            `,
        };
    }

    1131() { // 26_SYS_DB_GEN_METHODS > (COMMON:37)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'genReplaceByIdWithMultipleMethods',
                    label: 'genReplaceByIdWithMultipleMethods',
                    path: '/genReplaceByIdWithMultipleMethods',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let setValue = await g.sys.db.gen.saveSingleOrMultipleGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "customer_id": 78899,
                        "first_name": "DHADAK",
                        "last_name": "PATEL",
                        "phone": 6123456789,
                        "last_update": "2006-02-15T04:34:33.827Z",
                        "pincode": 356589,
                        "shipping_id": 3
                    }
                });
                let replaceValue = await g.sys.db.gen.replaceByIdGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    id: 78899,
                    primaryKey: "customer_id",
                    updateData: {
                        "customer_id": 78899,
                        "first_name": "JETHALAL",
                        "last_name": "GADA",
                        "phone": 123456789,
                        "last_update": "2006-02-15T04:34:33.827Z",
                        "pincode": 356589,
                        "shipping_id": 3
                    }
                });
                let removeValue = await g.sys.db.gen.removeByIdGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    id: 78899,
                    primaryKey: "customer_id"
                });
                let getValue = await g.sys.db.gen.getByIdGen({
                    instance: 'mongodb',
                    database: 'inventory',
                    collection: 'customers',
                    id: 78899,
                    primaryKey: "customer_id"
                });
                return { setValue, replaceValue, removeValue, getValue };
            };
            module.exports = main;
            `,
        };
    }

    1134() { // 19_CUSTOM_APIS > (COMMON:82)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'streamApisDetailExamineMysql',
                    label: 'streamApisDetailExamineMysql',
                    path: '/streamApisDetailExamineMysql',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = customApi;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                await g.sys.db.saveSingleOrMultiple({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    saveData: [
                        {
                            "id": 401,
                            "name": "Zeel",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 9999999,
                            "owner_id": 6,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        },
                        {
                            "id": 402,
                            "name": "Zandu",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 8888888,
                            "owner_id": 5,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 1
                        },
                        {
                            "id": 403,
                            "name": "Xerox",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 7777777,
                            "owner_id": 4,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        }
                    ]
                });

                let queryStream = [];
                await g.sys.db.queryByStream({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    deep: [{
                        s_key: "owner_id",
                        t_key: "customer_id",
                        t_col: "customers",
                        select: "customer_id,first_name"
                    }],
                    select: "id,owner_id",
                    sort: "-owner_id",
                    limit: 2,
                    find: {
                        "price": 42187
                    },
                    skip: 1,
                }, (item) => {
                    queryStream.push(item);
                });

                let getAllStreamDeepString = [];
                await g.sys.db.getAllByStream({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        deep: \`[{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]\`,
                        select: "id,owner_id",
                        sort: "-owner_id",
                        limit: 2,
                        find: \`{"price": 42187}\`,
                        skip: 1,
                    }
                }, (item) => {
                    getAllStreamDeepString.push(item);
                });

                let getAllStreamDeepStringiFy = [];
                await g.sys.db.getAllByStream({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        deep: JSON.stringify([{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]),
                        select: "id,owner_id,status",
                        limit: 2,
                        sort: "-category_id"
                    }
                }, (item) => {
                    getAllStreamDeepStringiFy.push(item);
                });

                let deleted = await g.sys.db.removeByQuery({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    find: {
                        "id": {
                            "$in": [401, 402, 403]
                        }
                    }
                });

                return { queryStream, getAllStreamDeepString, getAllStreamDeepStringiFy, deleted };
            };
            module.exports = main;
            `,
        };
    }

    1135() { // 19_CUSTOM_APIS > (COMMON:84)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'streamApisDetailExamineMongo',
                    label: 'streamApisDetailExamineMongo',
                    path: '/streamApisDetailExamineMongo',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = customApi;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                await g.sys.db.saveSingleOrMultiple({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    saveData: [
                        {
                            "id": 401,
                            "name": "Zeel",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 9999999,
                            "owner_id": 6,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        },
                        {
                            "id": 402,
                            "name": "Zandu",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 8888888,
                            "owner_id": 5,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 1
                        },
                        {
                            "id": 403,
                            "name": "Xerox",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 7777777,
                            "owner_id": 4,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        }
                    ]
                });

                let queryStream = [];
                await g.sys.db.queryByStream({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    deep: [{
                        s_key: "owner_id",
                        t_key: "customer_id",
                        t_col: "customers",
                        select: "customer_id,first_name"
                    }],
                    select: "id,owner_id",
                    sort: "-owner_id",
                    limit: 2,
                    find: {
                        "price": 42187
                    },
                    skip: 1,
                }, (item) => {
                    queryStream.push(item);
                });

                let getAllStreamDeepString = [];
                await g.sys.db.getAllByStream({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        deep: \`[{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]\`,
                        select: "id,owner_id",
                        sort: "-owner_id",
                        limit: 2,
                        find: \`{"price": 42187}\`,
                        skip: 1,
                    }
                }, (item) => {
                    getAllStreamDeepString.push(item);
                });

                let getAllStreamDeepStringiFy = [];
                await g.sys.db.getAllByStream({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        deep: JSON.stringify([{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]),
                        select: "id,owner_id,status",
                        limit: 2,
                        sort: "-category_id"
                    }
                }, (item) => {
                    getAllStreamDeepStringiFy.push(item);
                });

                let deleted = await g.sys.db.removeByQuery({
                    instance: "mongodb",
                    database: "inventory",
                    collection: "products",
                    find: {
                        "id": {
                            "$in": [401, 402, 403]
                        }
                    }
                });

                return { queryStream, getAllStreamDeepString, getAllStreamDeepStringiFy, deleted };
            };
            module.exports = main;
            `,
        };
    }

    1137() { // 19_CUSTOM_APIS > (COMMON:88)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'streamApisDetailExaminePostgresql',
                    label: 'streamApisDetailExaminePostgresql',
                    path: '/streamApisDetailExaminePostgresql',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = customApi;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let instanceName = "postgresql";
                let databaseName = "inventory";
                let collectionName = "products";

                let savedData = await g.sys.db.saveSingleOrMultiple({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    saveData: [
                        {
                            "id": 401,
                            "name": "Zeel",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 9999999,
                            "owner_id": 6,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        },
                        {
                            "id": 402,
                            "name": "Zandu",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 8888888,
                            "owner_id": 5,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 1
                        },
                        {
                            "id": 403,
                            "name": "Xerox",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 7777777,
                            "owner_id": 4,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        }
                    ]
                });

                let queryStream = [];
                await g.sys.db.queryByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    deep: [{
                        s_key: "owner_id",
                        t_key: "customer_id",
                        t_col: "customers",
                        select: "customer_id,first_name"
                    }],
                    select: "id,owner_id",
                    sort: "-owner_id",
                    limit: 2,
                    find: {
                        "price": 42187
                    },
                    skip: 1,
                }, (item) => {
                    queryStream.push(item);
                });

                let getAllStreamDeepString = [];
                await g.sys.db.getAllByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    queryParams: {
                        deep: \`[{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]\`,
                        select: "id,owner_id",
                        sort: "-owner_id",
                        limit: 2,
                        find: \`{"price": 42187}\`,
                        skip: 1,
                    }
                }, (item) => {
                    getAllStreamDeepString.push(item);
                });

                let getAllStreamDeepStringiFy = [];
                await g.sys.db.getAllByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    queryParams: {
                        deep: JSON.stringify([{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]),
                        select: "id,owner_id,status",
                        limit: 2,
                        sort: "-category_id"
                    }
                }, (item) => {
                    getAllStreamDeepStringiFy.push(item);
                });


                let deleted = await g.sys.db.removeByQuery({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    find: {
                        "id": {
                            "$in": [savedData[0].id, savedData[1].id, savedData[2].id]
                        }
                    }
                });

                return { queryStream, getAllStreamDeepString, getAllStreamDeepStringiFy, deleted };
            };
            module.exports = main;
            `,
        };
    }

    1138() { // 19_CUSTOM_APIS > (COMMON:90)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'streamApisDetailExamineMariadb',
                    label: 'streamApisDetailExamineMariadb',
                    path: '/streamApisDetailExamineMariadb',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = customApi;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let instanceName = "mariadb";
                let databaseName = "inventory";
                let collectionName = "products";

                let savedData = await g.sys.db.saveSingleOrMultiple({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    saveData: [
                        {
                            "name": "Zeel",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 9999999,
                            "owner_id": 6,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        },
                        {
                            "name": "Zandu",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 8888888,
                            "owner_id": 5,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 1
                        },
                        {
                            "name": "Xerox",
                            "description": "Legacy",
                            "image_url": "http://placeimg.com/640/480/cats",
                            "price": 42187,
                            "category_id": 7777777,
                            "owner_id": 4,
                            "created_at": "2021-02-07T15:40:00.000Z",
                            "status": 0
                        }
                    ]
                });

                let queryStream = [];
                await g.sys.db.queryByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    deep: [{
                        s_key: "owner_id",
                        t_key: "customer_id",
                        t_col: "customers",
                        select: "customer_id,first_name"
                    }],
                    select: "id,owner_id",
                    sort: "-owner_id",
                    limit: 2,
                    find: {
                        "price": 42187
                    },
                    skip: 1,
                }, (item) => {
                    queryStream.push(item);
                });

                let getAllStreamDeepString = [];
                await g.sys.db.getAllByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    queryParams: {
                        deep: \`[{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]\`,
                        select: "id,owner_id",
                        sort: "-owner_id",
                        limit: 2,
                        find: \`{"price": 42187}\`,
                        skip: 1,
                    }
                }, (item) => {
                    getAllStreamDeepString.push(item);
                });

                let getAllStreamDeepStringiFy = [];
                await g.sys.db.getAllByStream({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    queryParams: {
                        deep: JSON.stringify([{
                            s_key: "owner_id",
                            t_key: "customer_id",
                            t_col: "customers",
                            select: "customer_id,first_name"
                        }]),
                        select: "id,owner_id,status",
                        limit: 2,
                        sort: "-category_id"
                    }
                }, (item) => {
                    getAllStreamDeepStringiFy.push(item);
                });

                let deleted = await g.sys.db.removeByQuery({
                    instance: instanceName,
                    database: databaseName,
                    collection: collectionName,
                    find: {
                        "id": {
                            "$in": [savedData[0].id, savedData[1].id, savedData[2].id]
                        }
                    }
                });

                return { queryStream, getAllStreamDeepString, getAllStreamDeepStringiFy, deleted };
            };
            module.exports = main;
            `,
        };
    }

    1142() { // 23_ALL_EVENTS > (COMMON:31)
        return {
            name: 'myEvent_Update',
            apiCodeStr: `
                        import * as T from 'types';
                        async function main(g:T.IAMGlobal) {
                            let tokenUser = await g.sys.system.getToken({
                                u: "one", p: "one"
                            });
                            let dbopt1 = await g.sys.db.saveSingleOrMultiple({
                                instance: 'mongodb',
                                database: 'inventory',
                                collection: 'customers',
                                saveData: {
                                    "customer_id": 5656,
                                    "first_name": "Guru",
                                    "last_name": "Jodie",
                                    "phone": 30000340058,
                                    "last_update": "2021-09-23T06:39:45.000Z",
                                    "pincode": 47285,
                                    "shipping_id": 50846
                                },
                                headers: { "x-am-authorization": tokenUser.token }
                            });
                            return { dbopt1 };
                        };
                        module.exports = main;
            `,
            id: 0,
            _id: '',
            active: true,
            eventListeners: [
                {
                    name: 'MySql_Event_listener_bk',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    let tokenUser = await g.sys.system.getToken({
                                        u: "testApiUser", p: "12345"
                                    });
                                    let dbopt1 = await g.sys.db.saveSingleOrMultiple({
                                        instance: 'mongodb',
                                        database: 'inventory',
                                        collection: 'customers',
                                        saveData: {
                                            "customer_id": 5656,
                                            "first_name": "Guru",
                                            "last_name": "Jodie",
                                            "phone": 3000034004,
                                            "last_update": "2021-09-23T06:39:45.000Z",
                                            "pincode": 47285,
                                            "shipping_id": 50846
                                        },
                                        headers: { "x-am-authorization": tokenUser.token }
                                    });
                                    let dbopt2 = await g.sys.db.saveSingleOrMultiple({
                                        instance: 'mongodb',
                                        database: 'inventory',
                                        collection: 'customers',
                                        saveData: {
                                            "customer_id": 5657,
                                            "first_name": "Guru2",
                                            "last_name": "Jodie",
                                            "phone": 3000034005,
                                            "last_update": "2021-09-23T06:39:45.000Z",
                                            "pincode": 47285,
                                            "shipping_id": 50846
                                        },
                                    });
                                    return { dbopt1, dbopt2 };
                                };
                                module.exports = main;
                    `,
                    id: 0,
                },
            ],
            user: '',
        };
    }

    1143() { // 23_ALL_EVENTS > (COMMON:48)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'testEventEmit',
                    label: 'testEventEmit',
                    path: '/testEventEmit',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };
                module.exports = main;
                `,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let getValue = g.sys.system.emitEvent("myEvent_Update","MySql_Event_listener_bk");
                return {getValue};
            };
            module.exports = main;`,
        };
    }

    1145() { // 19_CUSTOM_APIS > (NEGATIVE_TESTING:37)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'wrongToken',
                    label: 'wrongToken',
                    path: '/wrongToken',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
            import * as T from 'types';
            async function main(g:T.IAMGlobal) {
                let tokenUser = await g.sys.system.getToken({
                    u: "one", p: "one"
                });
                let dbcall = await g.sys.db.saveSingleOrMultiple({
                    instance: 'mysql_8',
                    database: 'inventory',
                    collection: 'customers',
                    saveData: {
                        "first_name": "BOB Marley",
                        "customer_id": 2345,
                        "last_name": "kadiya",
                        "last_update": "2006-02-14T23:04:33.000Z",
                        "phone": 245345345,
                        "pincode": 345444
                    },
                    headers: { "x-am-authorization": tokenUser?.token || '' }
                }); return { hello: 'world', dbcall };
            }; module.exports = main;`,
        };
    }

    1146() { // 23_ALL_EVENTS > (COMMON:37)
        return {
            find: {
                $or: [
                    {
                        customer_id: {
                            $in: [
                                5656,
                                5657,
                            ],
                        },
                    },
                    {
                        first_name: 'Bhv4ewhs',
                    },
                ],
            },
        };
    }

    1147() { // 29_VERSION_APIS > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'customApiVersionTest',
                    label: 'customApiVersionTest',
                    path: '/customApiVersionTest',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g:T.IAMGlobal) {
                            return { hello: 'Jigar' };
                        };
                        module.exports = main;
                       `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\n/**\r\n * [req, res, sys] are global objects available.\r\n */\r\nasync function main(g:T.IAMGlobal) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                    _id: '626907be37e976d3b71f7a48',
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Mayur' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.1',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Bhavesh' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.2',
                    version: '1.0.2',
                    isActive: true,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Jigar' };
                                };
                                module.exports = main;
                    `,
                },
            ],
        };
    }

    1148() { // 29_VERSION_APIS > (COMMON:3)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'customApiVersionTest',
                    label: 'customApiVersionTest',
                    path: '/customApiVersionTest',
                    enableCaching: true,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g:T.IAMGlobal) {
                            return { hello: 'Jigar' };
                        };
                        module.exports = main;
                       `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\n/**\r\n * [req, res, sys] are global objects available.\r\n */\r\nasync function main(g:T.IAMGlobal) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                    _id: '626907be37e976d3b71f7a48',
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Mayur' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.1',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Bhavesh' };
                                };
                                module.exports = main;
                    `,
                },
            ],
        };
    }

    1149() { // 29_VERSION_APIS > (COMMON:6)
        return {
            name: 'schedulerVersionTest',
            label: 'schedulerVersionTest',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/5 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            schedulerCode: `
                         import * as T from 'types';
                         async function main(g:T.IAMGlobal) {
                             return { hello: 'Jigar' };
                         };
                         module.exports = main;
                    `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\n/**\r\n * [req, res, sys] are global objects available.\r\n */\r\nasync function main(g:T.IAMGlobal) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Bhavesh' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.1',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Mayur' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.2',
                    version: '1.0.2',
                    isActive: true,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Jigar' };
                                };
                                module.exports = main;
                    `,
                },
            ],
        };
    }

    1150() { // 29_VERSION_APIS > (COMMON:8) update scheduler
        return {
            _id: '',
            name: 'schedulerVersionTest',
            label: 'schedulerVersionTest',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/5 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            schedulerCode: `
                         import * as T from 'types';
                         async function main(g:T.IAMGlobal) {
                             return { hello: 'Jigar' };
                         };
                         module.exports = main;
                    `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\n/**\r\n * [req, res, sys] are global objects available.\r\n */\r\nasync function main(g:T.IAMGlobal) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                },
                {
                    name: '1.0.0',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'Bhavesh' };
                                };
                                module.exports = main;
                    `,
                },
                {
                    name: '1.0.1',
                    version: '1.0.1',
                    isActive: false,
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g:T.IAMGlobal) {
                                    return { hello: 'World' };
                                };
                                module.exports = main;
                    `,
                },
            ],
        };
    }

    1151() { // 29_VERSION_APIS > (COMMON:10)
        return {
            name: 'UtilityClassVersionTest',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'world';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'Mayur';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
                    `,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'Bhavesh';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
                    `,
                },
                {
                    name: 'v2',
                    version: '1.0.1',
                    isActive: true,
                    apiCodeStr: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'Jigar';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
                    `,
                },
            ],
        };
    }

    1152() { // 29_VERSION_APIS > (COMMON:11)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'utilityClassVersionTestCustomApi',
                    label: 'utilityClassVersionTestCustomApi',
                    path: '/utilityClassVersionTestCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = main;`,
            functionCode: `
                        import * as T from 'types';
                        import * as vt from 'utils/UtilityClassVersionTest'
                        async function main(g:T.IAMGlobal) {
                            let hello = vt.add();
                            return { hello };
                        };
                        module.exports = main;
                       `,
        };
    }

    1153() { // 29_VERSION_APIS > (COMMON:13)
        return {
            name: 'UtilityClassVersionTest',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'world';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'Mayur';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
                    `,
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: `
                           class UtilityClassVersionTest {
                                add() {
                                    return 'Bhavesh';
                                }
                            }
                            let temp = new UtilityClassVersionTest();
                            export = temp;
                    `,
                },
            ],
        };
    }

    1154() { // 14_CALL_EXTERNAL_API > (MONGODB:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'eta',
                    label: 'eta',
                    path: '/eta',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                return { hello: 'This is response from public custom API of AM.' };
            };
            module.exports = main;`,
        };
    }

    1155() { // 14_CALL_EXTERNAL_API > (MONGODB:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'tc',
                    label: 'tc',
                    path: '/tc',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;`,
        };
    }

    1156() { // 19_CUSTOM_APIS > (COMMON:94)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeHtml',
                    label: 'contentTypeHtml',
                    path: '/contentTypeHtml',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.contentType = T.EContentType.HTML;
                return "<!DOCTYPE html><html><body><h1>My First Heading </h1><p> My first paragraph.</p></body></html>";
            };
            module.exports = main;`,
        };
    }

    1157() { // 19_CUSTOM_APIS > (COMMON:96)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeHtmlWithObject',
                    label: 'contentTypeHtmlWithObject',
                    path: '/contentTypeHtmlWithObject',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.contentType = T.EContentType.HTML;
                return {hello: 'world'};
            };
            module.exports = main;`,
        };
    }

    1158() { // 19_CUSTOM_APIS > (COMMON:98)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeHtmlWithErrorMessage',
                    label: 'contentTypeHtmlWithErrorMessage',
                    path: '/contentTypeHtmlWithErrorMessage',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = 400;
                g.res.contentType = T.EContentType.HTML;
                g.res.errors = [{code: 400, message: 'error message'}];
                return \`<html><body></body></html>\`;
            };
            module.exports = main;`,
        };
    }

    1159() { // 19_CUSTOM_APIS > (COMMON:100)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeText',
                    label: 'contentTypeText',
                    path: '/contentTypeText',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.contentType = T.EContentType.TEXT;
                return "Hello world here very long text.";
            };
            module.exports = main;`,
        };
    }

    1160() { // 19_CUSTOM_APIS > (COMMON:102)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeTextWithError',
                    label: 'contentTypeTextWithError',
                    path: '/contentTypeTextWithError',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = 400;
                g.res.contentType = T.EContentType.TEXT;
                g.res.errors = [{code: 400, message: 'error message'}];
                return "Hello world here very long text.";
            };
            module.exports = main;`,
        };
    }

    1161() { // 19_CUSTOM_APIS > (COMMON:104)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeTextWithObject',
                    label: 'contentTypeTextWithObject',
                    path: '/contentTypeTextWithObject',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = 400;
                g.res.contentType = T.EContentType.TEXT;
                g.res.errors = [{code: 400, message: 'error message'}];
                return {hello:"world"};
            };
            module.exports = main;`,
        };
    }

    1162() { // 19_CUSTOM_APIS > (COMMON:106)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeYaml',
                    label: 'contentTypeYaml',
                    path: '/contentTypeYaml',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.contentType = T.EContentType.YAML;
                return { hello: 'world' };
            };
            module.exports = main;`,
        };
    }

    1163() { // 19_CUSTOM_APIS > (COMMON:108)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'contentTypeXml',
                    label: 'contentTypeXml',
                    path: '/contentTypeXml',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.INTERNAL_SERVER_ERROR;
                g.res.contentType = T.EContentType.XML;
                g.res.errors = [{ code: 400, message: "Error message here." }];
                g.res.output = {'hello':'world'};
                g.res.shared = {'name':'Joe'};
            };
            module.exports = main;`,
        };
    }

    1164() { // 19_CUSTOM_APIS > (COMMON:110)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeBadRequest',
                    label: 'statusCodeBadRequest',
                    path: '/statusCodeBadRequest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = 200;
                g.res.statusCode = T.EStatusCode.BAD_REQUEST;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1165() { // 19_CUSTOM_APIS > (COMMON:112)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeCreated',
                    label: 'statusCodeCreated',
                    path: '/statusCodeCreated',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.CREATED;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1166() { // 19_CUSTOM_APIS > (COMMON:114)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeForbidden',
                    label: 'statusCodeForbidden',
                    path: '/statusCodeForbidden',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.FORBIDDEN;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1167() { // 19_CUSTOM_APIS > (COMMON:116)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeOk',
                    label: 'statusCodeOk',
                    path: '/statusCodeOk',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.OK;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1168() { // 19_CUSTOM_APIS > (COMMON:118)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeResourceNotFound',
                    label: 'statusCodeResourceNotFound',
                    path: '/statusCodeResourceNotFound',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.RESOURCE_NOT_FOUND;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1169() { // 19_CUSTOM_APIS > (COMMON:120)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeUnauthorized',
                    label: 'statusCodeUnauthorized',
                    path: '/statusCodeUnauthorized',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.UNAUTHORIZED;
                g.res.contentType = T.EContentType.XML;
            };
            module.exports = main;`,
        };
    }

    1170() { // 27_OTHERS > (COMMON:30)
        return {
            type: 'MONGO_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMongoDb',
            label: 'instanceTestMongoDb',
            connectionString: 'connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1171() { // 27_OTHERS > (COMMON:31)
        return {
            _id: '626e38809ded8b44135b9509',
            name: 'instanceTestMongoDb',
            label: 'instanceTestMongoDb',
            type: 'MONGO_DB',
            active: true,
            formType: 'CONNECTION_STRING',
            connectionString: 'connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1172() { // 27_OTHERS > (COMMON:32)
        return {
            type: 'MONGO_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMongoDb',
            label: 'instanceTestMongoDb',
            connectionString: 'connectionString.mongodb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: {
                _id: `${ST.g.adminUser._id.toString()}`,
                active: true,
                name: `${ST.g.adminUser.name}`,
                userType: `${ST.g.adminUser.userType}`,
                apiPath: `${ST.g.adminUser.apiPath}`,
            },
            isFromSaveInstance: true,
        };
    }

    1173() { // 27_OTHERS > (COMMON:36)
        return {
            type: 'MYSQL_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMysql',
            label: 'instanceTestMysql',
            connectionString: 'mysql://root:root@127.0.0.1/sakila',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1174() { // 27_OTHERS > (COMMON:37)
        return {
            _id: '626e38809ded8b44135b9509',
            name: 'instanceTestMysql',
            label: 'instanceTestMysql',
            type: 'MYSQL_DB',
            active: true,
            formType: 'CONNECTION_STRING',
            connectionString: 'mysql://root:root@127.0.0.1/sakila',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1175() { // 27_OTHERS > (COMMON:38)
        return {
            type: 'MYSQL_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMysql',
            label: 'instanceTestMysql',
            connectionString: 'connectionString.mysql_8',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: {
                _id: `${ST.g.adminUser._id.toString()}`,
                active: true,
                name: `${ST.g.adminUser.name}`,
                userType: `${ST.g.adminUser.userType}`,
                apiPath: `${ST.g.adminUser.apiPath}`,
            },
            isFromSaveInstance: true,
        };
    }

    1176() { // 27_OTHERS > (COMMON:42)
        return {
            type: 'MARIA_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMariaDb',
            label: 'instanceTestMariaDb',
            connectionString: 'connectionString.mariadb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1177() { // 27_OTHERS > (COMMON:43)
        return {
            _id: '626e38809ded8b44135b9509',
            name: 'instanceTestMariaDb',
            label: 'instanceTestMariaDb',
            type: 'MARIA_DB',
            active: true,
            formType: 'CONNECTION_STRING',
            connectionString: 'connectionString.mariadb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1178() { // 27_OTHERS > (COMMON:44)
        return {
            type: 'MARIA_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestMariaDb',
            label: 'instanceTestMariaDb',
            connectionString: 'connectionString.mariadb',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: {
                _id: `${ST.g.adminUser._id.toString()}`,
                active: true,
                name: `${ST.g.adminUser.name}`,
                userType: `${ST.g.adminUser.userType}`,
                apiPath: `${ST.g.adminUser.apiPath}`,
            },
            isFromSaveInstance: true,
        };
    }

    1179() { // 27_OTHERS > (COMMON:48)
        return {
            type: 'POSTGRE_SQL_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestPostgreSql',
            label: 'instanceTestPostgreSql',
            connectionString: 'connectionString.postgresql',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1180() { // 27_OTHERS > (COMMON:49)
        return {
            _id: '626e38809ded8b44135b9509',
            name: 'instanceTestPostgreSql',
            label: 'instanceTestPostgreSql',
            type: 'POSTGRE_SQL_DB',
            active: true,
            formType: 'CONNECTION_STRING',
            connectionString: 'connectionString.postgresql',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: `${ST.g.adminUser._id.toString()}`,
        };
    }

    1181() { // 27_OTHERS > (COMMON:50)
        return {
            type: 'POSTGRE_SQL_DB',
            formType: 'CONNECTION_STRING',
            name: 'instanceTestPostgreSql',
            label: 'instanceTestPostgreSql',
            connectionString: 'connectionString.postgresql',
            username: null,
            password: null,
            privilege: null,
            maxPoolConnections: 10,
            user: {
                _id: `${ST.g.adminUser._id.toString()}`,
                active: true,
                name: `${ST.g.adminUser.name}`,
                userType: `${ST.g.adminUser.userType}`,
                apiPath: `${ST.g.adminUser.apiPath}`,
            },
            isFromSaveInstance: true,
        };
    }

    1188() { // 19_CUSTOM_APIS > (COMMON:122)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeNoContent',
                    label: 'statusCodeNoContent',
                    path: '/statusCodeNoContent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.statusCode = T.EStatusCode.NO_CONTENT;
                g.res.contentType = T.EContentType.JSON;
            };
            module.exports = main;`,
        };
    }

    1189() { // 19_CUSTOM_APIS > (COMMON:124)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'errorLogTest',
                    label: 'errorLogTest',
                    path: '/errorLogTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.logger.log("logs here");
                (null).toString();
                return "world";
            };
            module.exports = main;`,
        };
    }

    1190() { // 19_CUSTOM_APIS > (COMMON:126)
        return {
            instanceName: ST.g.instances.mysql_8.name,
            databaseName: 'inventory',
            collectionName: 'countries',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                        import * as T from 'types';
                        let instanceColSetting: T.IInstanceApiSettingsTypes = {
                            enableCaching: false,
                            amCanUseQueryApi: false,
                            apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                        };
                        module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    1191() { // 19_CUSTOM_APIS > (COMMON:127)
        return {
            instanceName: ST.g.instances.mysql_8.name,
            databaseName: 'inventory',
            collectionName: 'states',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                        import * as T from 'types';
                        let instanceColSetting: T.IInstanceApiSettingsTypes = {
                            enableCaching: false,
                            amCanUseQueryApi: false,
                            apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                        };
                        module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    1192() { // 19_CUSTOM_APIS > (COMMON:128)
        return {
            instanceName: ST.g.instances.mysql_8.name,
            databaseName: 'inventory',
            collectionName: 'cities',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                        import * as T from 'types';
                        let instanceColSetting: T.IInstanceApiSettingsTypes = {
                            enableCaching: false,
                            amCanUseQueryApi: false,
                            apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                        };
                        module.exports = instanceColSetting;
            `,
            user: ST.g.adminUser._id,
        };
    }

    1193() { // 19_CUSTOM_APIS > (COMMON:126)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'overridesCallExternalApi',
                    label: 'overridesCallExternalApi',
                    path: '/overridesCallExternalApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                let instanceName = "mysql_8";
                let databaseName = "inventory";
                let allData = await g.sys.system.callExternalApi([
                    {
                        url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/countries/save-single-or-multiple",
                        method: 'POST',
                        id: "saveCountryId",
                        body: {
                            country_name: "FINLAND"
                        },
                        postProcess: [{
                            from: 'saveCountryId.output.data.id',
                            to: 'saveStateId.body.country_id'
                        }]
                    },
                    {
                        type: 'sequential',
                        data: [
                            {
                                url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/states/save-single-or-multiple",
                                method: 'POST',
                                body: {
                                    state_name: "Oulu"
                                },
                                id: "saveStateId",
                                postProcess: [{
                                    from: 'saveStateId.output.data.id',
                                    to: 'saveCityId.body.state_id'
                                }]
                            },
                            {
                                url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/cities/save-single-or-multiple",
                                method: 'POST',
                                body: {
                                    city_name: "Vittis"
                                },
                                id: "saveCityId",
                            }
                        ]
                    },
                    {
                        type: 'parallel',
                        data: [
                            {
                                url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/cities/get-by-id/Vittis/city_name",
                                method: 'GET'
                            },
                            {
                                url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/states/get-by-id/Oulu/state_name",
                                method: 'GET'
                            },
                            {
                                url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/" + instanceName + "/"+ databaseName +"/countries/get-by-id/FINLAND/country_name",
                                method: 'GET'
                            }
                        ]
                    }

                ]);
                return { allData };
            };
            module.exports = main;`,
        };
    }

    1198() { // 19_CUSTOM_APIS > (COMMON:131)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'statusCodeAndErrorCode',
                    label: 'statusCodeAndErrorCode',
                    path: '/statusCodeAndErrorCode',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.contentType = T.EContentType.JSON;
                g.res.errors = [{code:401, message: "This is error"}];
                g.res.statusCode = 555;
                return "World";
            };
            module.exports = main;
            `,
        };
    }

    1199() { // 19_CUSTOM_APIS > (COMMON:133)
        return {
            apiId: 'GET_REDIS_KEY',
            // apiAccessType: 'TOKEN_ACCESS',
            // enableCaching: false,
            preHooks: [
                {
                    name: 'statusCode',
                    isActive: true,
                    hookCode: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    g.res.contentType = T.EContentType.JSON;
                                    g.res.errors = [{ code: 401, message: "This is error" }];
                                    g.res.statusCode = 555;
                                    g.res.output = { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    _id: <any>new mongodb.ObjectId(),
                },
            ],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1200() { // 19_CUSTOM_APIS > (COMMON:136)
        return {
            apiId: 'GET_REDIS_KEY',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [],
            postHooks: [],
            user: '',
            active: true,
            _id: '',
        };
    }

    1201() { // 19_CUSTOM_APIS > (COMMON:27A)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'getSetTtlRedisKeyInArray',
                    label: 'getSetTtlRedisKeyInArray',
                    path: '/getSetTtlRedisKeyInArray',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g) {
                await g.sys.cache.setKey("first_name", "John", 1);
                await g.sys.cache.setKey([
                    { "key": "gender", "value": "Male", "ttl": 1 },
                    { "key": "age", "value": "75" }
                ]);
                function sleep(time: number) {
                    return new Promise((resolve) => {
                        setTimeout(() => {resolve("");}, time);
                    });
                }
                await sleep(1500);
                let getRedis = await g.sys.cache.getKey("first_name");
                let getRedisArray = await g.sys.cache.getKey(["first_name", "gender", "age"]);
                return { getRedis, getRedisArray };
            };
            module.exports = main;
            `,
        };
    }

    1202() { // 31_WARNINGS_ERRORS > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'testWarnings',
                    label: 'testWarnings',
                    path: '/testWarnings',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.warnings = [{
                    code: 401,
                    message: "Message from Warnings!"
                }];
                g.res.errors = [{
                    code: 555,
                    message: "Message from Errors!"
                }];
                g.res.statusCode = 200;
                return { hello: 'world' };
            };
            module.exports = main;
            `,
        };
    }

    1203() { // 31_WARNINGS_ERRORS > (COMMON:3)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'testMultipleWarnings',
                    label: 'testMultipleWarnings',
                    path: '/testMultipleWarnings',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.warnings = [
                    {
                        code: 401,
                        message: "Message from Warnings 1!"
                    }, {
                        message: "Message from Warnings 2!"
                    }, {
                        code: 403,
                    }, {
                    }
                ];
                return { hello: 'world' };
            };
            module.exports = main;
            `,
        };
    }

    1204() { // 31_WARNINGS_ERRORS > (COMMON:3)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'throwErrorAndBreakExecution',
                    label: 'throwErrorAndBreakExecution',
                    path: '/throwErrorAndBreakExecution',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                let tokenUser = await g.sys.system.getToken({
                    u: "testApiUser",
                    p: "12345"
                });
                g.logger.log(tokenUser);
                let customers = await g.sys.db.getAll({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "customers",
                    queryParams: {
                        limit: 1
                    },
                    headers: {'x-am-authorization':tokenUser.token}

                });
                g.res.warnings = [
                    {
                        code: 401,
                        message: "Message from Warnings!"
                    }
                ];
                let products = await g.sys.db.getAll({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "products",
                    queryParams: {
                        limit: 1
                    },
                    headers: {'x-am-authorization':tokenUser.token}
                });
                g.res.output = {customers, products};
                throw g.res.errors = [
                    {
                        code: 400,
                        message: "Message from Errors!"
                    }
                ];
                let orders = await g.sys.db.getAll({
                    instance: "mysql_8",
                    database: "inventory",
                    collection: "orders",
                    queryParams: {
                        limit: 1
                    },
                    headers: {'x-am-authorization':tokenUser.token}
                });
                return { hello: 'world', customers, products, orders };
            };
            module.exports = main;
            `,
        };
    }

    1205() { // 31_WARNINGS_ERRORS > (COMMON:7)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1206() { // 31_WARNINGS_ERRORS > (COMMON:10)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            postHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [],
            user: '',
            active: true,
        };
    }

    1207() { // 31_WARNINGS_ERRORS > (COMMON:13)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 402, message:"This is warning from posthook!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1208() { // 31_WARNINGS_ERRORS > (COMMON:25)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            preHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1209() { // 31_WARNINGS_ERRORS > (COMMON:28)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            postHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [],
            user: '',
            active: true,
        };
    }

    1210() { // 31_WARNINGS_ERRORS > (COMMON:31)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            postHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 402, message:"This is warning from Post hook!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [{
                name: 'warning',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.warnings = [{code: 401, message:"This is warning!"}];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1211() { // 31_WARNINGS_ERRORS > (COMMON:34)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [
                                    { code: 400, message: "This is from Errors!" }
                                ];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1212() { // 31_WARNINGS_ERRORS > (COMMON:37)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            postHooks: [{
                name: 'errorsTestPostHooks',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [
                                    { code: 400, message: "This is from Errors!" }
                                ];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [],
            user: '',
            active: true,
        };
    }

    1213() { // 31_WARNINGS_ERRORS > (COMMON:40)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'errorsTestPostHooks',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [
                                    { code: 400, message: "This is from Errors!" }
                                ];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [
                                    { code: 401, message: "This is from PostHook Errors!" }
                                ];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1214() { // 31_WARNINGS_ERRORS > (COMMON:43)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1215() { // 31_WARNINGS_ERRORS > (COMMON:46)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            postHooks: [{
                name: 'errorsTestPostHook',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [],
            user: '',
            active: true,
        };
    }

    1216() { // 31_WARNINGS_ERRORS > (COMMON:49)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'errorsTestPostHook',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 401, message: "This is from Errors from PostHooks!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1217() { // 31_WARNINGS_ERRORS > (COMMON:52)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            preHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1218() { // 31_WARNINGS_ERRORS > (COMMON:55)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            postHooks: [{
                name: 'errorsTestPostHooks',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [],
            user: '',
            active: true,
        };
    }

    1219() { // 31_WARNINGS_ERRORS > (COMMON:58)
        return {
            apiId: 'GET_TABLE_META',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            sysApiSettingCode: `
                        import * as T from 'types';
                        let systemApi: T.ISystemApiSettingsTypes = {
                            enableCaching: false,
                            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                            authProviders: [],
                        };
                        module.exports = systemApi;
            `,
            postHooks: [{
                name: 'errorsTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 401, message: "This is from PostHook Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            preHooks: [{
                name: 'errorsTestPostHooks',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{ code: 400, message: "This is from Errors!" }];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1220() { // 31_WARNINGS_ERRORS > (COMMON:5A)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'setErrorAndContinueExecution',
                    label: 'setErrorAndContinueExecution',
                    path: '/setErrorAndContinueExecution',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                g.res.errors = [{code: 400, message: "This is error!"}];
                return { hello: 'world' };
            };
            module.exports = main;
            `,
        };
    }

    1221() { // 31_WARNINGS_ERRORS > (COMMON:5B)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'setErrorInPreHook',
                    label: 'setErrorInPreHook',
                    path: '/setErrorInPreHook',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    isActive: true,
                    preHooks: [
                        {
                            name: 'errorTest',
                            isActive: true,
                            hookCode: `import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{code: 400, message: "This is error!"}];
                            };
                            module.exports = main;`,
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                    postHooks: [],
                },
            ],
        };
    }

    1222() { // 31_WARNINGS_ERRORS > (COMMON:5C)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'setErrorInPostHook',
                    label: 'setErrorInPostHook',
                    path: '/setErrorInPostHook',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    isActive: true,
                    preHooks: [],
                    postHooks: [{
                        name: 'errorTest',
                        isActive: true,
                        hookCode: `import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{code: 400, message: "This is error!"}];
                            };
                            module.exports = main;`,
                        _id: <any>new mongodb.ObjectId(),
                    }],
                },
            ],
        };
    }

    1223() { // 31_WARNINGS_ERRORS > (COMMON:5D)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'setErrorInPrePostHook',
                    label: 'setErrorInPrePostHook',
                    path: '/setErrorInPrePostHook',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
            import * as T from 'types';
            async function main(g: T.IAMGlobal) {
                return { hello: 'world' };
            };
            module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                                import * as T from 'types';
                                async function main(g: T.IAMGlobal) {
                                    return { hello: 'world' };
                                };
                                module.exports = main;
                    `,
                    isActive: true,
                    preHooks: [{
                        name: 'errorTest',
                        isActive: true,
                        hookCode: `import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{code: 400, message: "This is error!"}];
                            };
                            module.exports = main;`,
                        _id: <any>new mongodb.ObjectId(),
                    }],
                    postHooks: [{
                        name: 'errorTest',
                        isActive: true,
                        hookCode: `import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.errors = [{code: 401, message: "This is error from PostHook!"}];
                            };
                            module.exports = main;`,
                        _id: <any>new mongodb.ObjectId(),
                    }],
                },
            ],
        };
    }

    1224() { // 30_PRE_HOOK > (COMMON:1)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.query.limit = 1;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1225() { // 30_PRE_HOOK > (COMMON:4)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [],
            postHooks: [{
                name: 'postHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.output[0].discount = 10;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1226() { // 30_PRE_HOOK > (COMMON:4)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.query.limit = 1;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.output[0].discount = 10;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1227() { // 30_PRE_HOOK > (COMMON:19)
        return {
            apiId: 'SCHEMA_GET_BY_ID',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.query.select = "price";
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1228() { // 30_PRE_HOOK > (COMMON:22)
        return {
            apiId: 'SCHEMA_GET_BY_ID',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [],
            postHooks: [{
                name: 'postHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.output.discount = 10;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1229() { // 30_PRE_HOOK > (COMMON:25)
        return {
            apiId: 'SCHEMA_GET_BY_ID',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.query.select = "category_id";
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.res.output.discount = 10;
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1230() { // 30_PRE_HOOK > (COMMON:28)
        return {
            apiId: 'SCHEMA_POST_BULK_INSERT',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "name": "Breti",
                                    "description": "Chief",
                                    "image_url": "http://placeimg.com/640/480/transport",
                                    "price": 52996,
                                    "category_id": 91832,
                                    "owner_id": 220,
                                    "created_at": "2022-05-08T22:28:30.681Z",
                                    "status": 1
                                };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHookBoth',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let addResponse = g.res.output;
                                let removeAdded = await g.sys.db.removeById({
                                    instance: "mysql_8",
                                    database: "inventory",
                                    collection: "products",
                                    id: g.res.output.id
                                });
                                return {addResponse, removeAdded};
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1231() { // 30_PRE_HOOK > (COMMON:31)
        return {
            apiId: 'SCHEMA_MASTER_SAVE',
            instance: '',
            databaseName: '',
            collectionName: '',
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "name": "Breti",
                                    "description": "Chief",
                                    "image_url": "http://placeimg.com/640/480/transport",
                                    "price": 52996,
                                    "category_id": 91832,
                                    "owner_id": 220,
                                    "created_at": "2022-05-08T22:28:30.681Z",
                                    "status": 1
                                };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let addResponse = g.res.output;
                                let removeAdded = await g.sys.db.removeById({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    id: g.res.output.id
                                });
                                return {addResponse, removeAdded};
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1232() { // 30_PRE_HOOK > (COMMON:37)
        return {
            apiId: 'SCHEMA_MASTER_SAVE',
            instance: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "id": 1955,
                                    "name": "Breti",
                                    "description": "Chief",
                                    "image_url": "http://placeimg.com/640/480/transport",
                                    "price": 52996,
                                    "category_id": 91832,
                                    "owner_id": 220,
                                    "created_at": "2022-05-08T22:28:30.681Z",
                                    "status": 1
                                };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let addResponse = g.res.output;
                                let removeAdded = await g.sys.db.removeById({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    id: g.res.output.id,
                                    primaryKey: "id"
                                });
                                return {addResponse, removeAdded};
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1233() { // 30_PRE_HOOK > (COMMON:49)
        return {
            apiId: 'SCHEMA_ARRAY_OPERATIONS',
            instance: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "find": {},
                                    "select": {"ages":1},
                                    "operations": [
                                        {
                                            "operation": "push",
                                            "path": "ages",
                                            "dataToPush": {
                                                "age": 2222,
                                                "birth_year": 1111
                                            }
                                        }
                                    ]
                                }
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                let agesLength = g.res.output[0][0].ages.length;
                                return g.res.output[0][0].ages[agesLength-1];
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1234() { // 30_PRE_HOOK > (COMMON:49)
        return {
            apiId: 'SCHEMA_PUT_UPDATE_BY_ID',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            import * as db from 'db-interfaces';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "phone": "1987654321"
                                };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                    import * as T from 'types';
                    async function main(g: T.IAMGlobal) {
                        g.res.output.oldPhone = 894631216;
                    };
                    module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1235() { // 30_PRE_HOOK > (COMMON:71)
        return {
            apiId: 'SCHEMA_UPDATE_MANY',
            instanceName: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            import * as db from 'db-interfaces';
                            async function main(g: T.IAMGlobal) {
                                await g.sys.db.saveSingleOrMultiple({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    saveData: {
                                        "id": 8912,
                                        "name": "Ram",
                                        "description": "Internal",
                                        "image_url": "http://placeimg.com/640/480/people",
                                        "price": 30929,
                                        "category_id": 3,
                                        "owner_id": 7,
                                        "created_at": "2021-02-07T21:25:00.000Z",
                                        "status": 0
                                    }
                                });
                                g.req.body = {
                                    find: { "id": 8912 },
                                    updateData: { "name": "Sita" }
                                }
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            import * as db from 'db-interfaces';
                            async function main(g: T.IAMGlobal) {
                                let getData = await g.sys.db.getById({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    id: 8912,
                                    primaryKey: "id"
                                });
                                let removeData = await g.sys.db.removeByQuery({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    find: { "id": 8912 }
                                });
                                let response = g.res.output;
                                return {getData, response, removeData};
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1237() { // 19_CUSTOM_APIS > (COMMON:20)
        return {
            user: '',
            sysApiSettingCode: "import * as T from 'types';\nlet systemApi: T.ISystemApiSettingsTypes = {\n    enableCaching: true,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: [],\n};\nmodule.exports = systemApi;",
            apiId: 'ENCRYPT_DATA',
        };
    }

    1238() { // 30_PRE_HOOK > (COMMON:86)
        return {
            apiId: 'SCHEMA_PUT_REPLACE_BY_ID',
            instance: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            import * as db from 'db-interfaces';
                            async function main(g: T.IAMGlobal) {
                                let saveData = await g.sys.db.saveSingleOrMultiple({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    saveData: {
                                        "id": 8912,
                                        "name": "Ram",
                                        "description": "Internal",
                                        "image_url": "http://placeimg.com/640/480/people",
                                        "price": 30929,
                                        "category_id": 3,
                                        "owner_id": 7,
                                        "created_at": "2021-02-07T21:25:00.000Z",
                                        "status": 0,
                                        "quantity": 45
                                    }
                                });
                                g.req.params.id = saveData._id;
                                g.req.body = {
                                    "id": 8912,
                                    "name": "Sita",
                                    "description": "Internal",
                                    "image_url": "http://placeimg.com/640/480/people",
                                    "price": 12345,
                                    "category_id": 3,
                                    "owner_id": 7,
                                    "created_at": "2021-02-07T21:25:00.000Z",
                                    "status": 0,
                                    "quantity": 45
                                };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [{
                name: 'postHook1Both',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            import * as db from 'db-interfaces';
                            async function main(g: T.IAMGlobal) {
                                let getData = await g.sys.db.getById({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    id: 8912,
                                    primaryKey: "id"
                                });
                                let removeData = await g.sys.db.removeByQuery({
                                    instance: "$instance",
                                    database: "inventory",
                                    collection: "products",
                                    find: { "id": 8912 }
                                });
                                return { getData, removeData };
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            user: '',
            active: true,
        };
    }

    1239() { // 32_LOGGER_LOGS > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: '$customApiName',
                    label: '$customApiName',
                    path: "/$customApiName",
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.res.contentType = $contentType;
                            g.logger.log('log');
                            g.logger.log({hello:'log'});
                            g.logger.log([{hello:'log'},'log_universe']);
                            g.logger.debug('debug');
                            g.logger.debug({hello:'debug'});
                            g.logger.debug([{hello:'debug'},'debug_universe']);
                            g.logger.error('error');
                            g.logger.error({hello:'error'});
                            g.logger.error([{hello:'error'},'error_universe']);
                            g.logger.info('info');
                            g.logger.info({hello:'info'});
                            g.logger.info([{hello:'info'},'info_universe']);
                            g.logger.warn('warn');
                            g.logger.warn({hello:'warn'});
                            g.logger.warn([{hello:'warn'},'warn_universe']);
                            $output
                        };
                        module.exports = main;
            `,
        };
    }

    1240() { // 30_PRE_HOOK > (NEGATIVE_TESTING:1)
        return {
            apiId: 'SCHEMA_GET_ALL',
            instance: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = {
                                    "name": "Breti",
                                    "description": "Chief",
                                    "image_url": "http://placeimg.com/640/480/transport",
                                    "price": 52996,
                                    "category_id": 91832,
                                    "owner_id": 220,
                                    "created_at": "2022-05-08T22:28:30.681Z",
                                    "status": 1
                                };
                                g.res.errors = [{code: 400, message: "This is error."}];
                                g.res.output = 'set_output';
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1241() { // 30_PRE_HOOK > (NEGATIVE_TESTING:40)
        return {
            apiId: 'SCHEMA_POST_AGGREGATE',
            instance: '',
            databaseName: '',
            collectionName: '',
            apiAccessType: 'TOKEN_ACCESS',
            enableCaching: false,
            preHooks: [{
                name: 'preHookTest',
                isActive: true,
                hookCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                g.req.body = [{"$project":{"name":{"$toLower":"Product"}}}];
                                g.res.errors = [{code: 400, message: "This is error."}];
                                g.res.output = 'set_output';
                            };
                            module.exports = main;
                `,
                _id: <any>new mongodb.ObjectId(),
            }],
            postHooks: [],
            user: '',
            active: true,
        };
    }

    1242() { // 32_LOGGER_LOGS > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'multiplePrePostHooks',
                    label: 'multiplePrePostHooks',
                    path: "/multiplePrePostHooks",
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {};
                        module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types'; \nasync function main(g: T.IAMGlobal) {};\nmodule.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: true,
                    preHooks: [
                        {
                            name: '1',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr = []; g.res.shared.preHookArr.push(1);}; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '2',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(2); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '3',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(3); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '4',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(4); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '5',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(5); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '6',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(6); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '7',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(7); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '8',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(8); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '9',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(9); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '10',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(10); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '11',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(11); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '12',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(12); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '13',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(13); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '14',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(14); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '15',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(15); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '16',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(16); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '17',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(17); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '18',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(18); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '19',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(19); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '20',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(20); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '21',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(21); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '22',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(22); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '23',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(23); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '24',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(24); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '25',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(25); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '26',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(26); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '27',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(27); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '28',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(28); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '29',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(29); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '30',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.preHookArr.push(30); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                    postHooks: [
                        {
                            name: '1',
                            isActive: true,
                            hookCode: "import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    g.res.shared.postHookArr = [];\n    g.res.shared.postHookArr.push(1);\ng.res.output = {postHookArr: g.res.shared.postHookArr, preHookArr: g.res.shared.preHookArr}\n\n};\nmodule.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '2',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(2); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '3',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(3); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '4',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(4); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '5',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(5); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '6',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(6); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '7',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(7); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '8',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(8); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '9',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(9); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '10',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(10); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '11',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(11); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '12',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(12); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '13',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(13); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '14',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(14); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '15',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(15); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '16',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(16); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '17',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(17); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '18',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(18); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '19',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(19); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '20',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(20); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '21',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(21); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '22',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(22); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '23',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(23); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '24',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(24); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '25',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(25); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '26',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(26); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '27',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(27); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '28',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(28); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '29',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(29); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                        {
                            name: '30',
                            isActive: true,
                            hookCode: "import * as T from 'types'; async function main(g: T.IAMGlobal) { g.res.shared.postHookArr.push(30); }; module.exports = main;",
                            _id: <any>new mongodb.ObjectId(),
                        },
                    ],
                },
            ],
        };
    }

    1243() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:14)
        return {
            find: {},
            select: { ages: 1 },
            operations: [
                {
                    operation: 'set',
                    dataToSet: {
                        'ages.$[item].birth_year': 1890,
                    },
                    arrayFilters: [
                        {
                            'item.age': 4,
                        },
                    ],
                },
            ],
        };
    }

    1244() { // 15_ARRAY_OPERATIONS_TEST > (COMMON:15)
        return {
            find: {},
            select: { ages: 1 },
            operations: [
                {
                    operation: 'set',
                    dataToSet: {
                        'ages.$[item].age': 4566,
                        'ages.$[item].birth_year': 1999,
                        'ages.$[item].birth_date': 29,
                    },
                    arrayFilters: [
                        {
                            'item.birth_year': 2001,
                        },
                    ],
                    upsert: true,
                },
            ],
        };
    }

    1245() { // 31_WARNINGS_ERRORS > (MONGODB:48)
        return {
            find: {},
            operations: [
                {
                    operation: 'push',
                    path: 'ages',
                    dataToPush: {
                        age: 2222,
                        birth_year: 1111,
                    },
                },
            ],
        };
    }

    1248() { // 19_CUSTOM_API > (COMMON:136)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: '$customApiName',
                    label: '$customApiName',
                    path: "/$customApiName",
                    enableCaching: false,
                    requestMethod: "$methodTypeChange",
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            g.logger.log("1234");
                            return "world";
                        };
                        module.exports = main;
            `,
        };
    }

    1022() { // QUERY_FOR_DELETE_DATA > (COMMON:6)
        return [
            {
                id: 150,
                name: 'Nathen',
                description: 'District',
                image_url: 'http://placeimg.com/640/480/technics',
                price: 90522,
                category_id: 2,
                owner_id: 1,
                created_at: '2021-08-24T01:11:06.111Z',
                status: 1,
            },
            {
                id: 151,
                name: 'Mattie',
                description: 'Customer',
                image_url: 'http://placeimg.com/640/480/technics',
                price: 30644,
                category_id: 3,
                owner_id: 2,
                created_at: '2021-08-24T00:40:04.757Z',
                status: 1,
            },
        ];
    }

    1023() { // QUERY_FOR_DELETE_DATA > (COMMON:102)
        return [
            {
                _id: '60ae24c8c37cd955cc144162',
                customer_id: 1,
                first_name: 'PENELOPE',
                last_name: 'GUINESS',
                phone: 123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 100050,
                shipping_id: 1,
            },
            {
                _id: '60ae2488c37cd955cc144161',
                customer_id: 2,
                first_name: 'NICK',
                last_name: 'WAHLBERG',
                phone: 1123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 111111,
                shipping_id: 2,
            },
            {
                _id: '60ae247ac37cd955cc144160',
                customer_id: 3,
                first_name: 'ED',
                last_name: 'CHASE',
                phone: 2123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 222222,
                shipping_id: 3,
            },
            {
                _id: '60ace1401efc56684403c68c',
                customer_id: 4,
                first_name: 'JENNIFER',
                last_name: 'DAVIS',
                phone: 3123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 100050,
                shipping_id: 4,
            },
            {
                _id: '60accda51efc56684403c685',
                customer_id: 5,
                first_name: 'JOHNNY',
                last_name: 'LOLLOBRIGIDA',
                phone: 4123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 485125,
                shipping_id: 1,
            },
            {
                _id: '606b7d364bebce00196eade7',
                customer_id: 6,
                first_name: 'JOHNNY',
                last_name: 'LOLLOBRIGIDA',
                phone: 5123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 123456,
                shipping_id: 2,
            },
            {
                _id: '606b75961055000018fa9d98',
                customer_id: 7,
                first_name: 'GRACE',
                last_name: 'MOSTEL',
                phone: 6123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 356589,
                shipping_id: 3,
            },
            {
                _id: '6064dd02730026001956663e',
                customer_id: 8,
                first_name: 'MATTHEW',
                last_name: 'JOHANSSON',
                phone: 7123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 100050,
                shipping_id: 4,
            },
            {
                _id: '6064dcb8730026001956663c',
                customer_id: 9,
                first_name: 'JOE',
                last_name: 'SWANK',
                phone: 8123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 251415,
                shipping_id: 1,
            },
            {
                _id: '6064c4c02bafb90018955299',
                customer_id: 10,
                first_name: 'CHRISTIAN',
                last_name: 'GABLE',
                phone: 9123456789,
                last_update: '2006-02-15T04:34:33.827Z',
                pincode: 100050,
            },
        ];
    }

    1247() { // 33_CUSTOM_API_ALL_DB > (COMMON:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: '$customApiName',
                    label: '$customApiName',
                    path: "/$customApiName",
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            functionCode: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            let getValue = await g.sys.db.query({
                                instance: "$instanceName",
                                database: "inventory",
                                collection: "cities",
                                getTotalCount: true,
                                headers: {'x-am-meta': 'true'}
                            },true);
                            let getValue1 = await g.sys.db.query({
                                instance: "$instanceName",
                                database: "inventory",
                                collection: "countries",
                            },true);
                            return { hello: 'world', getValue, getValue1 };
                        };
                        module.exports = main;
            `,
        };
    }

    1002() {
        return [
            {
                customer_id: 7958,
                first_name: 'June',
                last_name: 'Sage',
                phone: '9246360323',
                pincode: 789456,
                shipping_id: 2,
                last_update: '2021-06-14T16:39:01.857Z',
            },
            {
                customer_id: 7959,
                first_name: 'Vincent',
                last_name: 'Damian',
                phone: '9390985594',
                pincode: 789456,
                shipping_id: 2,
                last_update: '2021-06-14T13:06:05.930Z',
            },
        ];
    }

    1003() {
        return [
            {
                customer_id: 8946,
                first_name: 'Rafael',
                last_name: 'Janiya',
                phone: '9864791846',
                pincode: 789456,
                shipping_id: 2,
                last_update: '2021-06-14T11:38:37.478Z',
            },
            {
                first_name: 'Tiana',
                last_name: 'Lysanne',
                phone: '9492300252',
                pincode: 789456,
                shipping_id: 2,
                last_update: '2021-06-15T03:58:50.683Z',
            },
        ];
    }
}
const temp = new Body1();
export default temp;
