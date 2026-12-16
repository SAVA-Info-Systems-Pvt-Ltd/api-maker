import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';

class Body2 {
    1000() {
        return {
            name: 'myEvent',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [],
        };
    }

    1001() {
        return {
            name: 'myEvent_Update',
            apiCodeStr: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let myPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "id": 340,
                            "country_name": "myEvent"
                        }
                    })
                    return { myPostData: myPostData };
                };
                module.exports = main;
            `,
            id: 0,
            _id: '629f41157c55454d18fa0626',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'myEventListner',
                    apiCodeStr: `
                        import * as T from 'types';

                        async function main(g: T.IAMGlobal) {
                            let myPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "countries",
                                saveData: {
                                    "id": 340,
                                    "country_name": "myEvent"

                                }
                            })
                            return { myPostData: myPostData };
                        };
                        module.exports = main;
                    `,
                    id: 0,
                },
            ],
            __v: 0,
        };
    };;;;

    1007() {
        return {
            name: 'OneeUtility',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
                },
            ],
        };
    }

    1008() {
        return {
            _id: '625e4024b3f3e5e38eee6033',
            name: 'OneeUtility',
            folderPath: 'utils/',
            utilityClassCode: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
            utilityClassCodeJS: "\"use strict\";\r\nclass OneeUtility {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\r\n        return x * y;\r\n    }\r\n    sub(x, y) {\r\n        return x - y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n    perc(x, y) {\r\n        return (x * y) / 100;\r\n    }\r\n}\r\nlet temp = new OneeUtility();\r\nmodule.exports = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass OneeUtility {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\r\n        return x * y;\r\n    }\r\n    sub(x, y) {\r\n        return x - y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n    perc(x, y) {\r\n        return (x * y) / 100;\r\n    }\r\n}\r\nlet temp = new OneeUtility();\r\nmodule.exports = temp;",
                    isActive: false,
                    _id: '625e4024b3f3e5e38eee6034',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: 'Utility1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
                },
                {
                    name: 'Utility2',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: "class OneeUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n}\n\nlet temp = new OneeUtility();\nexport = temp;",
                },
            ],
            active: true,
            user: '',
            createdAt: '2022-04-19T04:52:52.983Z',
            updatedAt: '2022-04-19T04:52:52.983Z',
            __v: 0,
        };
    };

    1010() {
        return {
            _id: '',
            name: '',
            folderPath: 'utils/',
            utilityClassCode: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
            utilityClassCodeJS: "\"use strict\";\r\nclass OneUtility {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\r\n        return x * y;\r\n    }\r\n    sub(x, y) {\r\n        return x - y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n    perc(x, y) {\r\n        return (x * y) / 100;\r\n    }\r\n}\r\nlet temp = new OneUtility();\r\nmodule.exports = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass OneUtility {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\r\n        return x * y;\r\n    }\r\n    sub(x, y) {\r\n        return x - y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n    perc(x, y) {\r\n        return (x * y) / 100;\r\n    }\r\n}\r\nlet temp = new OneUtility();\r\nmodule.exports = temp;",
                    isActive: false,
                    _id: '625e4024b3f3e5e38eee6034',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: 'Utility1',
                    version: '1.0.0',
                    isActive: true,
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                },
                {
                    name: 'Utility2',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                },
            ],
            active: true,
            user: '',
            createdAt: '2022-04-19T04:52:52.983Z',
            updatedAt: '2022-04-19T04:52:52.983Z',
            __v: 0,
        };
    };

    1011() {
        return {
            name: 'MySql_Events_Update',
            apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\n"
                + 'async function main(g: T.IAMGlobal) {\n    '
                + '// Place your API code here.\n    '
                + 'let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({\n        '
                + 'instance: "mysql_admin",\n        '
                + 'database: "inventory",\n        '
                + 'collection: "countries",\n        '
                + 'saveData: {\n            "country_name": "mysql_Event"\n        }\n    })\n    '
                + 'return { mySqlPostData: mySqlPostData };\n};\n'
                + 'module.exports = main;',
            id: 0,
            _id: '62454ba11defe5c0b8e6ff44',
            active: true,
            eventListeners: [
                {
                    name: '',
                    apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\n"
                        + 'async function main(g: T.IAMGlobal) {\n    '
                        + '// Place your API code here.\n    '
                        + 'let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({\n        '
                        + 'instance: "mysql_admin",\n        '
                        + 'database: "inventory",\n        '
                        + 'collection: "countries",\n        '
                        + 'saveData: {\n            "country_name": "mysql_Event"\n        }\n    })\n    '
                        + 'return { mySqlPostData: mySqlPostData };\n};\n'
                        + 'module.exports = main;',
                    id: 0,
                },
            ],
            user: '',
        };
    }

    1012() {
        return {
            name: 'MySql_Events_Update',
            apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\n"
                + 'async function main(g: T.IAMGlobal) {\n    '
                + '// Place your API code here.\n    '
                + 'let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({\n        '
                + 'instance: "mysql_admin",\n        '
                + 'database: "inventory",\n        '
                + 'collection: "countries",\n        '
                + 'saveData: {\n            "country_name": "mysql_Event"\n        }\n    })\n    '
                + 'return { mySqlPostData: mySqlPostData };\n};\n'
                + 'module.exports = main;',
            id: 0,
            _id: '62454ba11defe5c0b8e6ff44',
            active: true,
            eventListeners: [
                {
                    name: 'listenerFirst',
                    apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\n"
                        + 'async function main(g: T.IAMGlobal) {\n    '
                        + '// Place your API code here.\n    '
                        + 'let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({\n        '
                        + 'instance: "mysql_admin",\n        '
                        + 'database: "inventory",\n        '
                        + 'collection: "countries",\n        '
                        + 'saveData: {\n            "country_name": "mysql_Event"\n        }\n    })\n    '
                        + 'return { mySqlPostData: mySqlPostData };\n};\n'
                        + 'module.exports = main;',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                            apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\n/**\r\n * [req, res, sys] are global objects available.\r\n */\r\nasync function main(g: T.IAMGlobal) {\r\n    // Place your API code here.\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                            isActive: false,
                            _id: '625fac211f63a5115c97b7ee',
                        },
                        {
                            isActive: false,
                            apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                        },
                        {
                            name: 'Second',
                            version: '1.0.1',
                            isActive: true,
                            apiCodeStr: "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'world' };\n};\nmodule.exports = main;",
                        },
                    ],
                    id: 0,
                },
            ],
            user: '',
        };
    }

    1013() {
        return {
            name: 'myScheduler',
            label: 'myScheduler',
            isActive: true,
            user: ST.g.instances.postgresql,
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
                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "country_name": "NewZealand"
                        }
                    })
                    return { mySqlPostData: mySqlPostData };
                };
                module.exports = main;
            `,
        };
    }

    1014() {
        return {
            name: '',
            label: 'mySql_Scheduler',
            isActive: false,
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
                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "country_name": "NewZealand"
                        }
                    })
                    return { mySqlPostData: mySqlPostData };
                };
                module.exports = main;
            `,
        };
    }

    1015() {
        return {
            name: 'mySql_Scheduler',
            label: '',
            isActive: false,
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
                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "country_name": "NewZealand"
                        }
                    })
                    return { mySqlPostData: mySqlPostData };
                };
                module.exports = main;
            `,
        };
    }

    1016() {
        return {
            name: 'mySql_Schedul',
            label: 'mySql_Schedul',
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
            // "schedulerCode": "import * as T from 'types';\n\n/**\n * [req, res, sys] are global objects available.\n */\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({\n        instance: \"mysql_admin\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"Australia\"\n        }\n    })\n    console.log('scheduler_mysql jigar log start');    \n    console.log(mySqlPostData);\n    console.log('scheduler_mysql jigar log end');    \n    return { mySqlPostData: mySqlPostData };\n};\nmodule.exports = main;"
        };
    }

    1017() {
        return {
            name: 'rename URL',
            label: 'rename URL',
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
                async function main(g: T.IAMGlobal) {
                    let mySqlPostData = await sys.db.schema.saveSingleOrMultiple({
                        instance: "mysql_admin",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "country_name": "Australia"
                        }
                    })
                    return { mySqlPostData: mySqlPostData };
                };
                module.exports = main;
            `,
        };
    }

    1018() {
        return {
            _id: '6292073a7535568253925a9e',
            name: 'myScheduler',
            label: 'myScheduler_update',
            isActive: true,
            intervalArr: [
                {
                    timeZone: 'Asia/Calcutta',
                    timeInterval: '*/1 * * * * *',
                    customInterval: null,
                    active: true,
                },
            ],
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "countries",
                                saveData: {
                                        "country_name": "China"
                                        }
                            })
                            return { mySqlPostData: mySqlPostData };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "countries",
                                saveData: {
                                    "country_name": "Australia"
                                }
                            });
                            return { mySqlPostData: mySqlPostData };
                        }
                        ;
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '1451539333',
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '6292073a7535568253925aa0',
                },
            ],
            user: '',
            active: true,
            __v: 0,
        };
    }

    1021() {
        return {
            name: 'myScheduler2',
            label: 'myScheduler2',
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
                async function main(g: T.IAMGlobal) {
                    let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "countries",
                        saveData: {
                            "country_name": "SriLanka"
                        }
                    })
                    return { mySqlPostData: mySqlPostData };
                };
                module.exports = main;
            `,
        };
    }

    1022() {
        return {
            name: 'myScheduler2',
            label: 'myScheduler2_update',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeInterval: '*/5 * * * * *',
                    timeZone: 'Asia/Calcutta',
                    customInterval: null,
                    active: true,
                    _id: '6244757a3a66b6162479af8d',
                },
            ],
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "countries",
                                saveData: {
                                    "id": 304,
                                    "country_name": "Pakistan"
                                }
                            })
                            return { mySqlPostData: mySqlPostData };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let mySqlPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "countries",
                                saveData: {
                                    "id": 304,
                                    "country_name": "Bangladesh"
                                }
                            });
                            return { mySqlPostData: mySqlPostData };
                        }
                        ;
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '8904502784',
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '6292073a7535568253925aa0',
                },
            ],
        };
    }

    1035() {
        return {
            name: 'DevCheck',
            email: 'devcheck@temp.com',
            user: '',
            userType: 'DEVELOPER',
        };
    }

    1036() {
        return {
            name: 'Utilitycheck',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: "class Utilitycheck {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: "class Utilitycheck {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                },
            ],
        };
    }

    1037() {
        return {
            _id: '627249a4549e83d5e9dbe854',
            name: 'Utilitycheck',
            folderPath: 'utils/',
            utilityClassCode: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
            utilityClassCodeJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '627249a4549e83d5e9dbe855',
                },
            ],
            active: true,
            user: '',
            createdAt: '2022-05-04T09:38:44.591Z',
            updatedAt: '2022-05-04T09:57:29.476Z',
            __v: 0,
        };
    }

    1038() {
        return {
            _id: '627249a4549e83d5e9dbe854',
            name: 'Utilitycheck',
            folderPath: 'utils/',
            utilityClassCode: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
            utilityClassCodeJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '627249a4549e83d5e9dbe855',
                },
                {
                    version: '1.0.0',
                    name: '1.0.0',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: null,
                    _id: '62724f60549e83d5e9dbe8e3',
                    preHooks: [],
                    postHooks: [],
                },
                {
                    name: '1.0.1',
                    version: '1.0.1',
                    isActive: null,
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                },
            ],
            active: true,
            user: '',
            createdAt: '2022-05-04T09:38:44.591Z',
            updatedAt: '2022-05-04T10:03:12.087Z',
            __v: 0,
        };
    }

    1039() {
        return {
            _id: '627249a4549e83d5e9dbe854',
            name: 'Utilitycheck',
            folderPath: 'utils/',
            utilityClassCode: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
            utilityClassCodeJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                    _id: '627249a4549e83d5e9dbe855',
                },
                {
                    version: '1.0.0',
                    name: '1.0.0',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '62724f60549e83d5e9dbe8e3',
                },
                {
                    version: '1.0.1',
                    name: '1.0.1',
                    apiCodeStr: "class Utilitycheck {\n    add(x: number, y: number) {\n        return x + y;\n    }\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n        return x * y;\n    }\n    div(x: number, y: number) {\n        return x / y;\n    }\n}\n\nlet temp = new Utilitycheck();\nexport = temp;",
                    apiCodeStrJS: "\"use strict\";\r\nclass Utilitycheck {\r\n    add(x, y) {\r\n        return x + y;\r\n    }\r\n    multi(x, y) {\r\n        console.log('multi method call 3');\r\n        return x * y;\r\n    }\r\n    div(x, y) {\r\n        return x / y;\r\n    }\r\n}\r\nlet temp = new Utilitycheck();\r\nmodule.exports = temp;",
                    isActive: false,
                    _id: '62724fc6549e83d5e9dbe8f2',
                    preHooks: [],
                    postHooks: [],
                },
            ],
            active: true,
            user: '',
            createdAt: '2022-05-04T09:38:44.591Z',
            updatedAt: '2022-05-04T10:04:54.434Z',
            __v: 0,
        };
    }

    1040() {
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let main: T.ICustomApiSettingsTypes = {
                    name: 'UtilClassInCustAPI',
                    label: 'UtilClassInCustAPILabel',
                    path: '/UtilClassInCustAPIPath',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = main;
                `,
            functionCode: `
                import * as T from 'types';
                import * as uClass from 'utils/Utilitycheck';
                async function main(g:T.IAMGlobal) {
                    let ans = uClass.div(50,2);
                    return { hello: 'world', ans };
                };
                module.exports = main;
            `,
        };
    }

    1041() {
        return {
            name: 'sFirst',
            label: 'sFirst',
            isActive: null,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '*/10 * * * * *',
                    customInterval: null,
                    active: true,
                    id: 6,
                },
            ],
            schedulerCode: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    console.log('Scheduler sFirst Called.')\n    return { hello: 'sFirst' };\n};\nmodule.exports = main;",
        };
    }

    1042() {
        return {
            name: 'sSecond',
            label: 'sSecond',
            isActive: null,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '*/10 * * * * *',
                    customInterval: null,
                    active: true,
                    id: 6,
                },
            ],
            schedulerCode: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    console.log('Scheduler sSecond Called.')\n    return { hello: 'sSecond' };\n};\nmodule.exports = main;",
        };
    }

    1043() {
        return {
            name: 'eCheckInSysApi',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.gen.removeByQueryGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
            id: 14,
            _id: '6273f1fe86650caa9b8b31d8',
            active: true,
            eventListeners: [
                {
                    name: 'eChkGetList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCheckInSysApi\", {}, [\"eChkGetList\"]);\n\n    let gData = await g.sys.db.gen.getAllGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCheckInSysApi", {}, ["eChkGetList"]);\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCheckInSysApi\", {}, [\"eChkGetList\"]);\n\n    let gData = await g.sys.db.gen.getAllGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCheckInSysApi", {}, ["eChkGetList"]);\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                            isActive: true,
                            _id: '6273f36186650caa9b8b31ff',
                        },
                    ],
                    _id: '6273f36186650caa9b8b31fe',
                    id: 12,
                },
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCheckInSysApi\", {}, [\"eChkSaveList\"]);\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCheckInSysApi", {}, ["eChkSaveList"]);\r\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCheckInSysApi\", {}, [\"eChkSaveList\"]);\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCheckInSysApi", {}, ["eChkSaveList"]);\r\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                            isActive: true,
                            _id: '6273f37d86650caa9b8b320a',
                        },
                    ],
                    _id: '6273f37d86650caa9b8b3209',
                    id: 13,
                },
                {
                    name: 'eChkDelList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.gen.removeByQueryGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
                    id: 14,
                },
            ],
            user: '',
        };
    }

    1044() {
        return {
            name: 'eCInSysApiFirst',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.gen.removeByQueryGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
            id: 14,
            _id: '6273f1fe86650caa9b8b31d8',
            active: true,
            eventListeners: [
                {
                    name: 'eChkGetList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCInSysApiFirst\", {}, [\"eChkGetList\"]);\n\n    let gData = await g.sys.db.gen.getAllGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCInSysApiFirst", {}, ["eChkGetList"]);\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCInSysApiFirst\", {}, [\"eChkGetList\"]);\n\n    let gData = await g.sys.db.gen.getAllGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCInSysApiFirst", {}, ["eChkGetList"]);\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                            isActive: true,
                            _id: '6273f36186650caa9b8b31ff',
                        },
                    ],
                    _id: '6273f36186650caa9b8b31fe',
                    id: 12,
                },
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCInSysApiFirst\", {}, [\"eChkSaveList\"]);\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCInSysApiFirst", {}, ["eChkSaveList"]);\r\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    g.sys.system.emitEvent(\"eCInSysApiFirst\", {}, [\"eChkSaveList\"]);\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    g.sys.system.emitEvent("eCInSysApiFirst", {}, ["eChkSaveList"]);\r\n    let sData = await g.sys.db.gen.saveSingleOrMultipleGen({\r\n        instance: "mongodb",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                            isActive: true,
                            _id: '6273f37d86650caa9b8b320a',
                        },
                    ],
                    _id: '6273f37d86650caa9b8b3209',
                    id: 13,
                },
                {
                    name: 'eChkDelList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.gen.removeByQueryGen({\n        instance: \"mongodb\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
                    id: 14,
                },
            ],
            user: '',
        };
    }

    1045() {
        return {
            name: 'eventCheckMySql',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
            id: 16,
            _id: '627504f0a8e2886a0510fe8c',
            active: true,
            eventListeners: [
                {
                    name: 'eChkGetList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.getAll({\r\n        instance: "$instance",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '-1982940232',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.getAll({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '-9996366689',
                            isActive: true,
                            _id: '627505f6a8e2886a0510feaa',
                        },
                    ],
                    _id: '627505f6a8e2886a0510fea9',
                    id: 14,
                },
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '4398736022',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '6311876992',
                            isActive: true,
                            _id: '6275061aa8e2886a0510feb7',
                        },
                    ],
                    _id: '6275061aa8e2886a0510feb6',
                    id: 15,
                },
                {
                    name: 'eChkDelList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
                    id: 16,
                },
            ],
            user: '',
        };
    }

    1046() {
        return {
            name: 'eventCMySqlFirst',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
            id: 9,
            _id: '627521e8a8e2886a05111053',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    id: 9,
                },
            ],
            createdAt: '2022-05-06T13:26:00.118Z',
            updatedAt: '2022-05-06T13:26:00.118Z',
            __v: 0,
        };
    }

    1049() {
        return {
            name: 'eventCheckMariaDb',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
            id: 16,
            _id: '627504f0a8e2886a0510fe8c',
            active: true,
            eventListeners: [
                {
                    name: 'eChkGetList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '-4502659733',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.gen.getAllGen({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '-6027675354',
                            isActive: true,
                            _id: '627505f6a8e2886a0510feaa',
                        },
                    ],
                    _id: '627505f6a8e2886a0510fea9',
                    id: 14,
                },
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '1111050867',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "mysql_admin",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '2231383101',
                            isActive: true,
                            _id: '6275061aa8e2886a0510feb7',
                        },
                    ],
                    _id: '6275061aa8e2886a0510feb6',
                    id: 15,
                },
                {
                    name: 'eChkDelList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
                    id: 16,
                },
            ],
            user: '',
        };
    }

    1050() {
        return {
            name: 'eventCMariaDbFirst',
            folderPath: 'utils/',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
            id: 9,
            _id: '627521e8a8e2886a05111053',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    id: 9,
                },
            ],
            createdAt: '2022-05-06T13:26:00.118Z',
            updatedAt: '2022-05-06T13:26:00.118Z',
            __v: 0,
        };
    }

    1051() {
        return {
            name: 'eventCheckPostgreSql',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA1\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
            id: 16,
            _id: '627504f0a8e2886a0510fe8c',
            active: true,
            eventListeners: [
                {
                    name: 'eChkGetList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.getAll({\r\n        instance: "$instance",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '-7740159507',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let gData = await g.sys.db.getAll({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n    });\n    g.logger.log(gData);\n    return gData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let gData = await g.sys.db.getAll({\r\n        instance: "$instance",\r\n        database: "inventory",\r\n        collection: "countries",\r\n    });\r\n    g.logger.log(gData);\r\n    return gData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '-2110705352',
                            isActive: true,
                            _id: '627505f6a8e2886a0510feaa',
                        },
                    ],
                    _id: '627505f6a8e2886a0510fea9',
                    id: 14,
                },
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"id\": 304,\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "$instance",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                    apiCodeStrJSHash: '7569199665',
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"id\": 304,\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                            apiCodeStrJS: '"use strict";\r\nObject.defineProperty(exports, "__esModule", { value: true });\r\nasync function main(g) {\r\n    let sData = await g.sys.db.saveSingleOrMultiple({\r\n        instance: "$instance",\r\n        database: "inventory",\r\n        collection: "countries",\r\n        saveData: {\r\n            "country_name": "USA1"\r\n        }\r\n    });\r\n    return sData;\r\n}\r\n;\r\nmodule.exports = main;',
                            apiCodeStrJSHash: '3979370082',
                            isActive: true,
                            _id: '6275061aa8e2886a0510feb7',
                        },
                    ],
                    _id: '6275061aa8e2886a0510feb6',
                    id: 15,
                },
                {
                    name: 'eChkDelList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let dData = await g.sys.db.removeByQuery({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        find: {\n            \"country_name\": \"USA\"\n        }\n    });\n    return dData;\n};\nmodule.exports = main;",
                    id: 16,
                },
            ],
            user: '',
        };
    }

    1052() {
        return {
            name: 'eventCPostgreSqlFirst',
            apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"id\": 304,\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
            id: 9,
            _id: '627521e8a8e2886a05111053',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'eChkSaveList',
                    apiCodeStr: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    let sData = await g.sys.db.saveSingleOrMultiple({\n        instance: \"$instance\",\n        database: \"inventory\",\n        collection: \"countries\",\n        saveData: {\n            \"id\": 304,\n            \"country_name\": \"USA1\"\n        }\n    });\n    return sData;\n};\nmodule.exports = main;",
                    id: 9,
                },
            ],
            createdAt: '2022-05-06T13:26:00.118Z',
            updatedAt: '2022-05-06T13:26:00.118Z',
            __v: 0,
        };
    }

    1055() {
        return {
            name: 'intervalCheck',
            label: 'intervalCheck',
            isActive: null,
            user: '',
            schedulerCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    return { hello: 'intervalCheck' };
                };
                module.exports = main;
            `,
        };
    }

    1056() {
        return {
            name: 'intervalCheck',
            label: 'intervalCheck',
            isActive: null,
            user: '',
            intervalArr: [],
            schedulerCode: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    // Place your API code here.\n    return { hello: 'intervalCheck' };\n};\nmodule.exports = main;",
        };
    }

    1057() {
        return {
            user: '',
            functionCode: "import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n    return { hello: 'uCheck' };\n};\nmodule.exports = main;",
            functionBasicInfo: "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'uCheck',\n    label: 'uCheck',\n    path: '/uCheck',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,};\nmodule.exports = customApi;",
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1058() {
        return {
            _id: '628451b02a21fa42ac4da858',
            name: 'uCheck',
            label: 'uCheck',
            path: '/uCheck',
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: 'utilCheck' };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    return { hello: 'uCheck' };
                };
                module.exports = main;
            `,
            functionCodeJSHash: '-102206917',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'uCheck',
                    label: 'uCheck',
                    path: '/uCheck',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            functionBasicInfoJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                const T = require("types");
                let customApi = {
                    name: 'uCheck',
                    label: 'uCheck',
                    path: '/uCheck',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            requestMethod: 'POST',
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        async function main(g: T.IAMGlobal) {
                            return { hello: 'utilCheck' };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            return { hello: 'uCheck' };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '-6873176563',
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '628451b02a21fa42ac4da859',
                },
            ],
            user: '',
            active: true,
            __v: 0,
        };
    }

    1059() {
        return {
            name: 'sCheck75',
            label: 'sCheck75',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '0 * * * * *',
                    customInterval: null,
                    active: true,
                    id: 3,
                },
            ],
            schedulerCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: 'sCheck' };
                };
                module.exports = main;
            `,
        };
    }

    1061() { // 27_OTHERS > (COMMON:72) <SYS SUPPORT IN UTILITY>
        return {
            user: '',
            functionCode: `
                import * as T from 'types';
                import * as uClass from 'utils/Sys_utility'
                async function main(g: T.IAMGlobal) {
                    let utilCheck = await uClass.chkSchedulerStatus(g);
                    return { hello: 'sysSupportInUtility', utilCheck };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'sysSupportInUtility',
                    label: 'sysSupportInUtility',
                    path: '/sysSupport-InUtility',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1062() { // 27_OTHERS > (COMMON:73) <SYS SUPPORT IN UTILITY>
        return {
            name: 'Sys_utility',
            user: '',
            folderPath: 'utils/',
            utilityClassCode: `
                class Sys_utility {

                add(x: number, y: number) {
                    return x + y;
                }

                multi(x: number, y: number) {
                    return x * y;
                }
            }
            let temp = new Sys_utility();
            export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: true,
                    apiCodeStr: `
                        class Sys_utility {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        multi(x: number, y: number) {
                            return x * y;
                        }
                    }

                    let temp = new Sys_utility();
                    export = temp;
                    `,
                },
            ],
        };
    }

    1063() { // 27_OTHERS > (COMMON:74) <SYS SUPPORT IN UTILITY>
        return {
            _id: '6286065a0979fa567f533212',
            name: 'Sys_utility',
            folderPath: 'utils/',
            utilityClassCode: `
                class Sys_utility {
                    add(x: number, y: number) {
                        return x + y;
                    }
                    chkSchedulerStatus(s) {
                        return "";
                    }
                }
                let temp = new Sys_utility();
                export = temp;
            `,
            utilityClassCodeJS: `
                "use strict";
                class Sys_utility {
                    add(x, y) {
                        return x + y;
                    }
                    multi(x, y) {
                        console.log('multi method call 3');
                        return x * y;
                    }
                }
                let temp = new Sys_utility();
                module.exports = temp;
            `,
            utilityClassCodeJSHash: '-135295010',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        class Sys_utility {
                        add(x: number, y: number) {
                            return x + y;
                        }
                        chkSchedulerStatus(s) {
                            return "";
                        }
                    }
                    let temp = new Sys_utility();
                    export = temp;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        class Sys_utility {
                            add(x, y) {
                                return x + y;
                            }
                            multi(x, y) {
                                console.log('multi method call 3');
                                // this.vm.emit('console.log', 'multi method call 1 inside utility class');
                                return x * y;
                            }
                        }
                        let temp = new Sys_utility();
                        module.exports = temp;
                    `,
                    apiCodeStrJSHash: '-9152397247',
                    isActive: true,
                    _id: '6286065a0979fa567f533213',
                    preHooks: [],
                    postHooks: [],
                },
            ],
            active: true,
            user: '',
            __v: 0,
        };
    }

    1064() { // 27_OTHERS > (COMMON:77) <SCHEMA SUPPORT IN CUSTOM API>
        return {
            user: '',
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: 'schemaCheckInCustomApi' };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'schemaCheckInCustomApi',
                    label: 'schemaCheckInCustomApi',
                    path: '/schemaCheck-InCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    reqBodySchema: {
                        fName: { __type: T.EType.string, validations: { required: true } },
                        lName: { __type: T.EType.string, validations: { required: true } },
                        mobile: { __type: T.EType.number, validations: { required: true } },
                        email: { __type: T.EType.string, validations: { email: true } },
                        isMarried: { __type: T.EType.boolean, },
                        dob: { __type: T.EType.date, },
                        version: [
                            {
                                name: { __type: T.EType.string, validations: { required: true } },
                                isActive: { __type: T.EType.string, validations: { required: true } }
                            }
                        ],
                    },
                    reqQueryParametersSchema:
                    {
                        qParam1: { __type: T.EType.string, validations: { required: true } },
                        qParam2: { __type: T.EType.number }
                    }
                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1065() { // 27_OTHERS > (COMMON:78) <SCHEMA SUPPORT IN CUSTOM API>
        return {
            _id: '6286f9afbe7f43ef3177c1ea',
            name: 'schemaCheckInCustomApi',
            label: 'schemaCheckInCustomApi',
            path: '/schemaCheckInCustomApi',
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let body = g.req.body;
                    let queryParam = g.req.query;
                    return { hello: 'schemaCustAPI', body, queryParam };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    let body = g.req.body;
                    let queryParam = g.req.query;
                    return { hello: 'schemaCustAPI', body, queryParam };
                };
                module.exports = main;
            `,
            functionCodeJSHash: '-328992908',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'schemaCheckInCustomApi',
                    label: 'schemaCheckInCustomApi',
                    path: '/schemaCheckInCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    reqBodySchema: {
                        fName: { __type: T.EType.string, validations: { required: true, maxLength: 5 } },
                        lName: { __type: T.EType.string, validations: { required: true } },
                        mobile: { __type: T.EType.number, validations: { required: true, min: 1000000000, max: 9999999999 } },
                        email: { __type: T.EType.string, validations: { email: true } },
                        isMarried: { __type: T.EType.boolean, validations: { required: true } },
                        isActive: { __type: T.EType.string },
                        dob: { __type: T.EType.date, validations: { required: true } },
                        version: [
                            {
                                name: { __type: T.EType.string },
                                isActive: { __type: T.EType.boolean, validations: { required: true } }
                            }
                        ],
                    },
                    reqQueryParametersSchema:
                    {
                        qParam1: { __type: T.EType.string, validations: { required: true } },
                        qParam2: { __type: T.EType.number }
                    }
                };
                module.exports = customApi;
            `,
            functionBasicInfoJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                const T = require("types");
                let customApi = {
                    name: 'schemaCheckInCustomApi',
                    label: 'schemaCheckInCustomApi',
                    path: '/schemaCheckInCustomApi',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    reqBodySchema: {
                        fName: { __type: T.EType.string, validations: { required: true, maxLength: 5 } },
                        lName: { __type: T.EType.string, validations: { required: true } },
                        mobile: { __type: T.EType.number, validations: { required: true, min: 1000000000, max: 9999999999 } },
                        email: { __type: T.EType.string, validations: { email: true } },
                        isMarried: { __type: T.EType.boolean, validations: { required: true } },
                        isActive: { __type: T.EType.string },
                        dob: { __type: T.EType.date, validations: { required: true } },
                        version: [
                            {
                                name: { __type: T.EType.string, validations: { required: true } },
                                isActive: { __type: T.EType.boolean, validations: { required: true } }
                            }
                        ],
                    },
                    reqQueryParametersSchema: {
                        qParam1: { __type: T.EType.string, validations: { required: true } },
                        qParam2: { __type: T.EType.number }
                    }
                };
                module.exports = customApi;
            `,
            requestMethod: 'POST',
            reqBodySchema: {
                fName: {
                    __type: 'string',
                    validations: {
                        required: true,
                        maxLength: 5,
                    },
                },
                lName: {
                    __type: 'string',
                    validations: {
                        required: true,
                    },
                },
                mobile: {
                    __type: 'number',
                    validations: {
                        required: true,
                        min: 1000000000,
                        max: 9999999999,
                    },
                },
                email: {
                    __type: 'string',
                    validations: {
                        email: true,
                    },
                },
                isMarried: {
                    __type: 'boolean',
                    validations: {
                        required: true,
                    },
                },
                isActive: {
                    __type: 'string',
                },
                dob: {
                    __type: 'date',
                    validations: {
                        required: true,
                    },
                },
                version: [
                    {
                        name: {
                            __type: 'string',
                            validations: {
                                required: true,
                            },
                        },
                        isActive: {
                            __type: 'boolean',
                            validations: {
                                required: true,
                            },
                        },
                    },
                ],
            },
            reqQueryParametersSchema: {
                qParam1: {
                    __type: 'string',
                    validations: {
                        required: true,
                    },
                },
                qParam2: {
                    __type: 'number',
                },
            },
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';

                        async function main(g: T.IAMGlobal) {
                            let body = g.req.body;
                            let queryParam = g.req.query;
                            return { hello: 'schemaCustAPI', body, queryParam };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let body = g.req.body;
                            let queryParam = g.req.query;
                            return { hello: 'schemaCustAPI', body, queryParam };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '-6674111205',
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '6286f9afbe7f43ef3177c1eb',
                },
            ],
            user: '',
            active: true,
            updatedAt: '2022-05-20T02:15:11.614Z',
            createdAt: '2022-05-20T02:15:11.614Z',
            __v: 0,
        };
    }

    1070() {
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'countries',
            apiId: 'SCHEMA_POST_BULK_INSERT',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    1071() {
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'countries',
            apiId: 'SCHEMA_POST_BULK_INSERT',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    1072() {
        return {
            name: 'sCheck76',
            label: 'sCheck76',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '0 * * * * *',
                    customInterval: null,
                    active: true,
                    id: 3,
                },
            ],
            schedulerCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return { hello: 'sCheck76' };
                };
                module.exports = main;
            `,
        };
    }

    1075() {
        return {
            user: '',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';

                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    return { hello: 'world' };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPICallEvent',
                    label: 'customAPICallEvent',
                    path: '/customAPICallEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1076() {
        return {
            _id: '',
            name: 'customAPICallEvent',
            label: 'customAPICallEvent',
            path: '/customAPICallEvent',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';

                async function main(g: T.IAMGlobal) {
                    let callEvent = await g.sys.system.emitEvent("myEvent_Update");
                    return { hello: 'world', callEvent };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    // Place your API code here.
                    return { hello: 'world' };
                };
                module.exports = main;
            `,
            functionCodeJSHash: '-7835655827',
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'customAPICallEvent',
                    label: 'customAPICallEvent',
                    path: '/customAPICallEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                };
                module.exports = customApi;
            `,
            functionBasicInfoJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                const T = require("types");
                let customApi = {
                    name: 'customAPICallEvent',
                    label: 'customAPICallEvent',
                    path: '/customAPICallEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            requestMethod: 'POST',
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        import * as db from 'db-interfaces';

                        async function main(g: T.IAMGlobal) {
                            let callEvent = await g.sys.system.emitEvent("myEvent_Update");
                            return { hello: 'world', callEvent };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            // Place your API code here.
                            return { hello: 'world' };
                        }
                        ;
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '-842662146',
                    isActive: true,
                    preHooks: [

                    ],
                    postHooks: [

                    ],
                    _id: '629f2a707c55454d18f879cf',
                },
            ],
            user: '',
            active: true,
            __v: 0,
        };
    }

    1078() { // 27_OTHERS > (VALIDATE DATA:1) <VALIDATE DATA FROM TABLE / CUSTOM API / THIRD PARTY API>
        return {
            user: '',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';
                async function main(g: T.IAMGlobal) {
                   let validDataForTable = await g.sys.system.isValidDataForTable({
                        instance: "$instance",
                        database: 'inventory',
                        collection: 'customers',
                        data: {
                            "contact_email": "jigar@example.com",
                            "customer_id": 1,
                            "last_name": "GUINESS",
                            "phone": 123456789,
                            "last_update": "2006-02-14T23:04:33.000Z",
                            "pincode": 100050,
                            "shipping_id": 1
                        }
                    });
                    return { hello: 'validDataForTable',validDataForTable };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'dataIsValidOrNot',
                    label: 'dataIsValidOrNot',
                    path: '/dataIsValidOrNot',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS
                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1079() { // 27_OTHERS > (VALIDATE DATA:1) <VALIDATE DATA FROM TABLE / CUSTOM API / THIRD PARTY API>
        return {
            _id: '',
            name: 'dataIsValidOrNot',
            label: 'dataIsValidOrNot',
            path: '/dataIsValidOrNot',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';
                async function main(g: T.IAMGlobal) {
                    let getCustomersData = await g.sys.db.getAll({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'customers'
                    })
                    let validDataOfTable = await g.sys.system.isValidDataForTable({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'customers',
                        data: getCustomersData,
                    });
                    return { hello: 'validDataOfTable',validDataOfTable };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    let getCustomersData = await g.sys.db.getAll({
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers'
                    })
                    let validDataOfTable = await g.sys.system.isValidDataForTable({
                        instance: 'mysql_8',
                        database: 'inventory',
                        collection: 'customers',
                        data: getCustomersData,
                    });
                    return { hello: 'validDataOfTable', validDataOfTable };
                }
                ;
                module.exports = main;
            `,
            functionBasicInfo: "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'dataIsValidOrNot',\n    label: 'dataIsValidOrNot',\n    path: '/dataIsValidOrNot',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS\n};\nmodule.exports = customApi;",
            functionBasicInfoJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nconst T = require(\"types\");\r\nlet customApi = {\r\n    name: 'dataIsValidOrNot',\r\n    label: 'dataIsValidOrNot',\r\n    path: '/dataIsValidOrNot',\r\n    enableCaching: false,\r\n    requestMethod: T.ERequestMethod.POST,\r\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS\r\n};\r\nmodule.exports = customApi;",
            requestMethod: 'POST',
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        import * as db from 'db-interfaces';

                        async function main(g: T.IAMGlobal) {
                            let getCustomersData = await g.sys.db.getAll({
                                instance: g.req.body.instance,
                                database: 'inventory',
                                collection: 'customers'
                            })
                            let validDataOfTable = await g.sys.system.isValidDataForTable({
                                instance: g.req.body.instance,
                                database: 'inventory',
                                collection: 'customers',
                                data: getCustomersData,
                            });
                            return { hello: 'validDataOfTable', validDataOfTable };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let getCustomersData = await g.sys.db.getAll({
                                instance: 'mysql_8',
                                database: 'inventory',
                                collection: 'customers'
                            })
                            let validDataOfTable = await g.sys.system.isValidDataForTable({
                                instance: 'mysql_8',
                                database: 'inventory',
                                collection: 'customers',
                                data: getCustomersData,
                            });
                            return { hello: 'validDataOfTable', validDataOfTable };
                        }
                        ;
                        module.exports = main;
                    `,
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '62b1965c8ad438336cb7471c',
                },
            ],
            user: '',
            active: true,
        };
    }


    1081() { // 27_OTHERS > (VALIDATE DATA:1) <VALIDATE DATA FROM TABLE / CUSTOM API / THIRD PARTY API>
        return {
            _id: '',
            name: 'dataIsValidOrNot',
            label: 'dataIsValidOrNot',
            path: '/dataIsValidOrNot',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';
                async function main(g: T.IAMGlobal) {
                    let validDataForTable = await g.sys.system.isValidDataForTable({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'customers',
                        data: {
                            "contact_email": "jigar@example.com",
                            "customer_id": 1,
                            "last_name": "GUINESS",
                            "phone": 123456789,
                            "last_update": "2006-02-14T23:04:33.000Z",
                            "pincode": 100050,
                            "shipping_id": 1
                        }
                    });
                    return { hello: 'validDataForTable',validDataForTable };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    let validDataForTable = await g.sys.system.isValidDataForTable({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'customers',
                        data: {
                            "contact_email": "jigar@example.com",
                            "customer_id": 1,
                            "last_name": "GUINESS",
                            "phone": 123456789,
                            "last_update": "2006-02-14T23:04:33.000Z",
                            "pincode": 100050,
                            "shipping_id": 1
                        }
                    });
                    return { hello: 'validDataForTable',validDataForTable };
                }
                ;
                module.exports = main;
            `,
            functionBasicInfo: "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'dataIsValidOrNot',\n    label: 'dataIsValidOrNot',\n    path: '/dataIsValidOrNot',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS\n};\nmodule.exports = customApi;",
            functionBasicInfoJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nconst T = require(\"types\");\r\nlet customApi = {\r\n    name: 'dataIsValidOrNot',\r\n    label: 'dataIsValidOrNot',\r\n    path: '/dataIsValidOrNot',\r\n    enableCaching: false,\r\n    requestMethod: T.ERequestMethod.POST,\r\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS\r\n};\r\nmodule.exports = customApi;",
            requestMethod: 'POST',
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        import * as db from 'db-interfaces';

                        async function main(g: T.IAMGlobal) {
                            let validDataForTable = await g.sys.system.isValidDataForTable({
                                instance: g.req.body.instance,
                                database: 'inventory',
                                collection: 'customers',
                                data: {
                                    "contact_email": "jigar@example.com",
                                    "customer_id": 1,
                                    "last_name": "GUINESS",
                                    "phone": 123456789,
                                    "last_update": "2006-02-14T23:04:33.000Z",
                                    "pincode": 100050,
                                    "shipping_id": 1
                                }
                            });
                            return { hello: 'validDataForTable',validDataForTable };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let validDataForTable = await g.sys.system.isValidDataForTable({
                                instance: g.req.body.instance,
                                database: 'inventory',
                                collection: 'customers',
                                data: {
                                    "contact_email": "jigar@example.com",
                                    "customer_id": 1,
                                    "last_name": "GUINESS",
                                    "phone": 123456789,
                                    "last_update": "2006-02-14T23:04:33.000Z",
                                    "pincode": 100050,
                                    "shipping_id": 1
                                }
                            });
                            return { hello: 'validDataForTable',validDataForTable };
                        }
                        ;
                        module.exports = main;
                    `,
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '62b1965c8ad438336cb7471c',
                },
            ],
            user: '',
            active: true,
        };
    }

    1082() { // 27_OTHERS > (VALIDATE DATA:30) <VALIDATE DATA FROM TABLE / CUSTOM API / THIRD PARTY API>
        return {
            user: '',
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let getCustomersData = await g.sys.db.getAll({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'customers'
                    })
                    return { hello: 'getCustomersData', getCustomersData };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                    import * as T from 'types';
                    let customApi: T.ICustomApiSettingsTypes = {
                        name: 'getCustomersData',
                        label: 'getCustomersData',
                        path: '/getCustomersData',
                        enableCaching: false,
                        requestMethod: T.ERequestMethod.POST,
                        apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                        reqBodySchema: {
                            fname: {
                                __type: T.EType.string,
                                validations: {
                                    required: true
                                }
                            },
                            age: {
                                __type: T.EType.number,
                                validations: {
                                    required: true
                                }
                            },
                            instance: T.EType.string
                        },
                        reqQueryParametersSchema: {
                            q1: {
                                __type: T.EType.boolean,
                                validations: {
                                    required: true
                                }
                            }
                        }
                    };
                    module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }



    1085() {
        return {
            name: 'eventAuthorizationCheck',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [],
        };
    }

    1086() {
        return {
            name: 'eventAuthorizationCheck',
            apiCodeStr: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {

                    let tokenUser = await g.sys.system.getToken({
                        u: "Riddhi",
                        p: "Riddhi"
                    });

                    let myPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "customers",
                        saveData: {
                            "first_name": "Jigar",
                            "last_name": "Goswami",
                            "phone": 300300300,
                            "last_update": "2022-07-13T23:04:33.000Z",
                            "pincode": 382330,
                            "shipping_id": 1
                        },
                        headers: {
                            "x-am-authorization": tokenUser?.token || ''
                        }
                    })
                    return { myPostData: myPostData };
                };
                module.exports = main;
            `,
            id: 0,
            _id: '629f41157c55454d18fa0626',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'myEventListner',
                    apiCodeStr: `
                        import * as T from 'types';

                        async function main(g: T.IAMGlobal) {

                            let tokenUser = await g.sys.system.getToken({
                                u: "Riddhi",
                                p: "Riddhi"
                            });

                            let myPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "customers",
                                saveData: {
                                    "first_name": "Jigar",
                                    "last_name": "Goswami",
                                    "phone": 300300301,
                                    "last_update": "2022-07-13T23:04:33.000Z",
                                    "pincode": 382330,
                                    "shipping_id": 1
                                },
                                headers: {
                                    "x-am-authorization": tokenUser?.token || ''
                                }
                            })
                            return { myPostData: myPostData };
                        };
                        module.exports = main;
                    `,
                    id: 0,
                },
            ],
            __v: 0,
        };
    }

    1087() {
        return {
            user: '',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';

                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    return { hello: 'world' };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'callEvent',
                    label: 'callEvent',
                    path: '/callEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1088() {
        return {
            _id: '629f2a707c55454d18f879ce',
            name: 'callEvent',
            label: 'callEvent',
            path: '/callEvent',
            functionCode: `
                import * as T from 'types';
                import * as db from 'db-interfaces';

                async function main(g: T.IAMGlobal) {
                    let callEvent = await g.sys.system.emitEvent("eventAuthorizationCheck");
                    return { hello: 'callEvent', callEvent };
                };
                module.exports = main;
            `,
            functionCodeJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                async function main(g) {
                    let callEvent = await g.sys.system.emitEvent("eventAuthorizationCheck");
                    return { hello: 'callEvent', callEvent };
                };
                module.exports = main;
            `,
            functionCodeJSHash: '-3977697756',
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'callEvent',
                    label: 'callEvent',
                    path: '/callEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,

                };
                module.exports = customApi;
            `,
            functionBasicInfoJS: `
                "use strict";
                Object.defineProperty(exports, "__esModule", { value: true });
                const T = require("types");
                let customApi = {
                    name: 'callEvent',
                    label: 'callEvent',
                    path: '/callEvent',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            requestMethod: 'POST',
            enableCaching: false,
            apiAccessType: 'TOKEN_ACCESS',
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: `
                        import * as T from 'types';
                        import * as db from 'db-interfaces';

                        async function main(g: T.IAMGlobal) {
                            let callEvent = await g.sys.system.emitEvent("eventAuthorizationCheck");
                            return { hello: 'callEvent', callEvent };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: `
                        "use strict";
                        Object.defineProperty(exports, "__esModule", { value: true });
                        async function main(g) {
                            let callEvent = await g.sys.system.emitEvent("eventAuthorizationCheck");
                            return { hello: 'callEvent', callEvent };
                        }
                        ;
                        module.exports = main;
                    `,
                    apiCodeStrJSHash: '-4893159927',
                    isActive: true,
                    preHooks: [],
                    postHooks: [],
                    _id: '629f2a707c55454d18f879cf',
                },
            ],
            user: '',
            active: true,
            __v: 0,
        };
    }

    1089() {
        return {
            name: 'eventAuthorizationCheck',
            apiCodeStr: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {

                    let tokenUser = await g.sys.system.getToken({
                        u: "testApiUser",
                        p: "12345"
                    });

                    let myPostData = await g.sys.db.saveSingleOrMultiple({
                        instance: "$instance",
                        database: "inventory",
                        collection: "customers",
                        saveData: {
                            "first_name": "Jigar",
                            "last_name": "Goswami",
                            "phone": 300300302,
                            "last_update": "2022-07-13T23:04:33.000Z",
                            "pincode": 382330,
                            "shipping_id": 1
                        },
                        headers: {
                            "x-am-authorization": tokenUser.token
                        }
                    })
                    return { myPostData: myPostData };
                };
                module.exports = main;
            `,
            id: 0,
            _id: '629f41157c55454d18fa0626',
            isAutomaticallyTriggerOnApiHit: false,
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'myEventListner',
                    apiCodeStr: `
                        import * as T from 'types';

                        async function main(g: T.IAMGlobal) {

                            let tokenUser = await g.sys.system.getToken({
                                u: "testApiUser",
                                p: "12345"
                            });

                            let myPostData = await g.sys.db.saveSingleOrMultiple({
                                instance: "$instance",
                                database: "inventory",
                                collection: "customers",
                                saveData: {
                                    "first_name": "Jigar",
                                    "last_name": "Goswami",
                                    "phone": 300300305,
                                    "last_update": "2022-07-13T23:04:33.000Z",
                                    "pincode": 382330,
                                    "shipping_id": 1
                                },
                                headers: {
                                    "x-am-authorization": tokenUser.token
                                }
                            })
                            return { myPostData: myPostData };
                        };
                        module.exports = main;
                    `,
                    id: 0,
                },
            ],
            __v: 0,
        };
    }

    1091() {
        return {
            user: '',
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let tokenUser = await g.sys.system.getToken({
                        name: 'customers_token',
                        u: 'PENELOPE',
                        p: 'GUINESS',
                    })
                    g.logger.log(tokenUser);
                    let respGetAll = await g.sys.db.getAll({
                        instance: g.req.body.instance,
                        database: 'inventory',
                        collection: 'cities'
                    })
                    respGetAll = respGetAll.slice(0,5);
                    return { hello: 'world', respGetAll };
                };
                module.exports = main;
            `,
            functionBasicInfo: `
                import * as T from 'types';

                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'amdbAuthorization',
                    label: 'amdbAuthorization',
                    path: '/amdbAuthorization',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = customApi;
            `,
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1092() {
        return {
            name: 'customers_token',
            u: 'PENELOPE',
            p: 'GUINESS',
        };
    }

    1093() {
        return {
            _id: '62c7e697c63e3d6003b4dd0a',
            name: 'authoriaztion_AMDB_Event',
            isAutomaticallyTriggerOnApiHit: null,
            triggerOnApis: [],
            user: '',
            active: true,
            eventListeners: [
                {
                    name: 'authoriaztion_AMDB_Event_List',
                    apiCodeStr: `
                        import * as T from 'types';
                        import * as db from 'db-interfaces';

                        async function main(g: T.IAMGlobal) {
                            // Place your API code here.
                            let tokenUser = await g.sys.system.getToken({
                                name: 'customers_token',
                                u: 'PENELOPE',
                                p: 'GUINESS',
                            })
                            g.logger.log(tokenUser);
                            let respGetAll = await g.sys.db.getAll({
                                instance: g.req.eventData.instance,
                                database: 'inventory',
                                collection: 'cities',
                                headers: {
                                    "x-am-user-authorization": tokenUser.token
                                }
                            })
                            respGetAll = respGetAll.slice(0, 5);
                            return { hello: 'authoriaztion_AMDB_Event_List', respGetAll };
                        };
                        module.exports = main;
                    `,
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'authoriaztion_AMDB_Event_List' };\r\n}\r\n;\r\nmodule.exports = main;",
                    versions: [
                        {
                            version: '-1',
                            name: 'Original',
                            apiCodeStr: `
                                import * as T from 'types';
                                import * as db from 'db-interfaces';

                                async function main(g: T.IAMGlobal) {
                                    // Place your API code here.
                                    let tokenUser = await g.sys.system.getToken({
                                        name: 'customers_token',
                                        u: "PENELOPE",
                                        p: "GUINESS"
                                    })
                                    g.logger.log(tokenUser);
                                    let respGetAll = await g.sys.db.getAll({
                                        instance: "mysql_8",    //g.req.body.instance
                                        database: 'inventory',
                                        collection: 'cities',
                                        headers: {
                                            "x-am-user-authorization": tokenUser.token
                                        }
                                    })
                                    respGetAll = respGetAll.slice(0, 5);
                                    return { hello: 'authoriaztion_AMDB_Event_List', respGetAll };
                                };
                                module.exports = main;
                            `,
                            apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    // Place your API code here.\r\n    return { hello: 'authoriaztion_AMDB_Event_List' };\r\n}\r\n;\r\nmodule.exports = main;",
                            isActive: true,
                            _id: '62c7e71ac63e3d6003b4dd19',
                        },
                    ],
                    _id: '62c7e71ac63e3d6003b4dd18',
                },
            ],
            createdAt: '2022-07-08T08:11:03.643Z',
            updatedAt: '2022-07-08T08:13:14.858Z',
            __v: 0,
        };
    }

    1094() {
        return {
            user: '',
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let eventCall = await g.sys.system.emitEvent("authoriaztion_AMDB_Event", { "instance": "mysql_8" })
                    return { hello: 'world', eventCall };
                };
                module.exports = main;
            `,
            functionBasicInfo: "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'authCustApiEventCall',\n    label: 'authCustApiEventCall',\n    path: '/authCustApiEventCall',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = customApi;",
            apiDocs: '[{"insert":"### API "},{"insert":"Documentation","attributes":{"bold":true}},{"insert":"\\n"}]',
        };
    }

    1095() {
        return {
            name: 'authCustApiSechedulerCall',
            label: 'authCustApiSechedulerCall',
            isActive: true,
            user: '',
            intervalArr: [
                {
                    timeZone: 'Africa/Abidjan',
                    timeInterval: '0 0 0 1 */6 *',
                    customInterval: null,
                    active: true,
                    id: 1,
                },
            ],
            schedulerCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    // Place your API code here.
                    let tokenUser = await g.sys.system.getToken({
                        name: 'customers_token',
                        u: 'PENELOPE',
                        p: 'GUINESS',
                    })
                    g.logger.log(tokenUser);
                    let respGetAll = await g.sys.db.getAll({
                        instance: "mysql_8",    //g.req.body.instance
                        database: 'inventory',
                        collection: 'cities',
                        headers: {
                            "x-am-user-authorization": tokenUser.token
                        }
                    })
                    respGetAll = respGetAll.slice(0, 5);
                    return { hello: 'authCustApiSechedulerCall', respGetAll };
                };
                module.exports = main;
            `,
        };
    }

    1096() {
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'orders',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    1097() {
        return {
            instance: '',
            databaseName: 'inventory',
            collectionName: 'orders',
            apiId: '__COLLECTION_SETTINGS__',
            instanceApiSettingCode: `
                import * as T from 'types';
                let instanceColSetting: T.IInstanceApiSettingsTypes = {
                    enableCaching: false,
                    amCanUseQueryApi: false,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: ['products_token'],
                };
                module.exports = instanceColSetting;
            `,
            user: '',
        };
    }

    1098() {
        return {
            name: 'products_token',
            u: 'Mariam66',
            p: 'sdf',
        };
    }
}

const temp = new Body2();
export default temp;
