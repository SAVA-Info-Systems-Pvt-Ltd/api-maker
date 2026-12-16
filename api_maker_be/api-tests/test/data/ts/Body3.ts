import ST from '../../../SettingsTest';
import { ICustomApi_P } from '../../../src/app/interfaces/shared/models/ICustomApi';

class Body3 {
    3010() { // 32_LOGGER_LOGS > (COMMON:13)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'callExternalApiWithLogs',
                    label: 'callExternalApiWithLogs',
                    path: '/callExternalApiWithLogs',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,

            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let tokenUser = await g.sys.system.getToken({
                        u: "testApiUser", p: "12345"
                    });
                    let getData = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/schema/${ST.g.adminUser.apiPath}/mongodb/inventory/customers",
                        method: "GET",
                        timeout: 700000,
                        headers: {'x-am-authorization': tokenUser.token}
                    })).body;
                    g.logger.debug(getData);
                    return {getData};
                };
                module.exports = main;
            `,
        };
    }

    3011() { // 22_UTILITY > (NEGATIVE_TESTING:7)
        return {
            name: 'UniqueVersionName',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
                },
                {
                    version: 'first',
                    name: '1.0.1',
                    isActive: true,
                    apiCodeStr: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
                },
                {
                    version: 'first',
                    name: '1.0.2',
                    isActive: false,
                    apiCodeStr: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
                },
                {
                    version: 'first',
                    name: '1.0.3',
                    isActive: false,
                    apiCodeStr: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
                },
            ],
        };
    }

    3012() { // 22_UTILITY > (NEGATIVE_TESTING:8)
        return {
            name: 'UtilityCalculator',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                },
                {
                    version: 'second',
                    name: '1.0.0',
                    isActive: false,
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                },
                {
                    version: 'second',
                    name: '1.0.1',
                    isActive: true,
                    apiCodeStr: "class OneUtility {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new OneUtility();\nexport = temp;",
                },
            ],
        };
    }

    3013() { // 22_UTILITY > (NEGATIVE_TESTING:9,10)
        return {
            name: '',
            folderPath: 'utils/',
            user: '',
            utilityClassCode: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: "class UniqueVersionName {\n\n    add(x: number, y: number) {\n        return x + y;\n    }\n\n    multi(x: number, y: number) {\n        console.log('multi method call 3');\n\n        // this.vm.emit('console.log', 'multi method call 1 inside utility class');\n        return x * y;\n    }\n\n    sub(x: number, y: number) {\n        return x - y;\n    }\n\n    div(x: number, y: number) {\n        return x / y;\n    }\n\n    perc(x: number, y: number) {\n        return (x * y)/100;\n    }\n}\n\nlet temp = new UniqueVersionName();\nexport = temp;",
                },
            ],
        };
    }

    3015() { // 19_COMMON_APIS > (COMMON:148)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'writeReadFileBase64Content',
                    label: 'writeReadFileBase64Content',
                    path: '/writeReadFileBase64Content',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                import * as fs from 'fs';

                async function main(g: T.IAMGlobal) {
                    let base64Value = "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAIBAQIBAQICAgICAgICAwUDAwMDAwYEBAMFBwYHBwcGBwcICQsJCAgKCAcHCg0KCgsMDAwMBwkODw0MDgsMDAz/2wBDAQICAgMDAwYDAwYMCAcIDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAz/wAARCAAdABwDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD9/KKK8Z/bU/bh8K/sM+DfD+r+J7O+1FvFOsLomm2ttqOl6b59w0Ms2Dc6nd2lonywthXnDOxVUV2OKTklv/Vw/r7j2aivmb4xf8FUfAXwI8d/C7QfE2g+MdHn+Ko00WEmppYaS9hJfTx28UEtte3UF3PNHJKnnx2UFy1sCGmEaspb6Zq+V25ul2vmt1+IbOz7J/eFeaftRfs0W37UfgAaBdeKfFHhWEmVJ5NIFlcRX9vLE8M1tdWd/bXVjdQOjkFLi3k2nDLtYZr0uis5RUlZjTad0fIS/wDBGX4e6Vp2g6donjH4jeGtD0bTvDunXOl6bLpawaz/AGFqD6hp8lw72LzLtnkkzFbyQ2+1toiXC4+vaKK0cm9H3b+b3f4L5JLZEqKW3kvu0X9fPc//2Q==";
                    await fs.promises.writeFile('./uploads/small.jpg', base64Value, {encoding: 'base64'});
                    return {
                        __am__downloadFilePath: 'small.jpg'
                    };
                };
                module.exports = main;
            `,
        };
    }

    3016() { // 19_COMMON_APIS > (COMMON:150)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'writeReadFileBase64ContentWithZipFolder',
                    label: 'writeReadFileBase64ContentWithZipFolder',
                    path: '/writeReadFileBase64ContentWithZipFolder',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                import * as fs from 'fs';
                async function main(g: T.IAMGlobal) {
                    try {
                        await fs.promises.mkdir('uploads/some-docs');
                    } catch (e) {
                    }
                    let base64Value = "/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAIBAQIBAQICAgICAgICAwUDAwMDAwYEBAMFBwYHBwcGBwcICQsJCAgKCAcHCg0KCgsMDAwMBwkODw0MDgsMDAz/2wBDAQICAgMDAwYDAwYMCAcIDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAz/wAARCAAdABwDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD9/KKK8Z/bU/bh8K/sM+DfD+r+J7O+1FvFOsLomm2ttqOl6b59w0Ms2Dc6nd2lonywthXnDOxVUV2OKTklv/Vw/r7j2aivmb4xf8FUfAXwI8d/C7QfE2g+MdHn+Ko00WEmppYaS9hJfTx28UEtte3UF3PNHJKnnx2UFy1sCGmEaspb6Zq+V25ul2vmt1+IbOz7J/eFeaftRfs0W37UfgAaBdeKfFHhWEmVJ5NIFlcRX9vLE8M1tdWd/bXVjdQOjkFLi3k2nDLtYZr0uis5RUlZjTad0fIS/wDBGX4e6Vp2g6donjH4jeGtD0bTvDunXOl6bLpawaz/AGFqD6hp8lw72LzLtnkkzFbyQ2+1toiXC4+vaKK0cm9H3b+b3f4L5JLZEqKW3kvu0X9fPc//2Q==";
                    await fs.promises.writeFile('uploads/some-docs/small.jpg', base64Value, {encoding: 'base64'});
                    await fs.promises.writeFile('uploads/some-docs/two.txt', 'Some file content of one.txt');
                    await fs.promises.writeFile('uploads/DirectFile.txt', 'Some file content of one.txt');
                    return {
                        __am__downloadFileOrFolderPaths: ['some-docs', 'DirectFile.txt'], // it supports array, folder and file at same time
                        __am__downloadFolderFileName: 'HelloWork.zip'
                    };
                }
                module.exports = main;
            `,
        };
    }

    3017() { // 24_USERS_AND_PERMISSION > (COMMON:15)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveGroupWithInstanceDatabaseCollectionSupportedApisSchemaFields',
                    label: 'saveGroupWithInstanceDatabaseCollectionSupportedApisSchemaFields',
                    path: '/saveGroupWithInstanceDatabaseCollectionSupportedApisSchemaFields',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let group_permission_id = g.req.body.group_permission_id;
                    let instance_list = g.req.body.instance_list;
                    let userId = g.req.body.user;
                    let custom_api_list = g.req.body.custom_api_list;
                    let system_api_list = g.req.body.system_api_list;

                    let first_selected_instance = {};
                    let second_selected_instance = {};
                    for (let item of instance_list) {
                        if (item.name === 'mysql_8') first_selected_instance = item;
                        if (item.name === 'mongodb') second_selected_instance = item;
                    }

                    // get database list as per the selected databases
                    let getDataBaseList = await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/get-databases",
                        method: "POST",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: { instanceIds: [first_selected_instance._id, second_selected_instance._id] },
                    });
                    let mysql_inventory_db = "";
                    let mongodb_inventory_db = "";
                    for (let item of getDataBaseList.body.data[0]) {
                        if (item.instanceName === 'mysql_8' && item.db === 'inventory') mysql_inventory_db = item;
                    }
                    for (let item of getDataBaseList.body.data[1]) {
                        if (item.instanceName === 'mongodb' && item.db === 'inventory') mongodb_inventory_db = item;
                    }

                    // get collection list as per the selected databases
                    let getCollection = await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/get-collections",
                        method: "POST",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: [{"instanceName": first_selected_instance.name, "database": mysql_inventory_db.db}]
                    });
                    let getCollection1 = await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/get-collections",
                        method: "POST",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: [{"instanceName": second_selected_instance.name, "database": mongodb_inventory_db.db}]
                    });
                    let mysql_customer_collection = "";
                    let mongodb_product_collection = "";
                    let mongodb_array_operation_collection = "";
                    for (let item of getCollection.body.data[0]) {
                        if (item.instanceName === 'mysql_8' && item.name === 'customers') mysql_customer_collection = item;
                    }
                    for (let item of getCollection1.body.data[0]) {
                        if (item.instanceName === 'mongodb') {
                            if (item.name === 'products') mongodb_product_collection = item;
                            if (item.name === 'array_operation_tests') mongodb_array_operation_collection = item;
                        }
                    }

                    // get supported APIs
                    let getAPIs = await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/instance-api-list",
                        method: "POST",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: [
                            {
                                "name": mysql_customer_collection.name,
                                "instanceId": mysql_customer_collection.instanceId,
                                "instanceName": mysql_customer_collection.instanceName,
                                "databaseName": mysql_customer_collection.databaseName,
                                "_id": mysql_customer_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            },
                            {
                                "name": mongodb_product_collection.name,
                                "instanceId": mongodb_product_collection.instanceId,
                                "instanceName": mongodb_product_collection.instanceName,
                                "databaseName": mongodb_product_collection.databaseName,
                                "_id": mongodb_product_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            },
                            {
                                "name": mongodb_array_operation_collection.name,
                                "instanceId": mongodb_array_operation_collection.instanceId,
                                "instanceName": mongodb_array_operation_collection.instanceName,
                                "databaseName": mongodb_array_operation_collection.databaseName,
                                "_id": mongodb_array_operation_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            }
                        ]
                    });

                    let allApisIds = [];
                    for (let item of getAPIs.body.data) {
                        if (item.id === 'SCHEMA_GET_BY_ID') continue; // use in test case 24_USERS_AND_PERMISSION > COMMON > 28 (ticket 389)
                        allApisIds.push(item._id);
                    }

                    // get Schema Fields
                    let getSchemas = await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/instances/test/schemas",
                        method: "POST",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: [
                            {
                                "name": mysql_customer_collection.name,
                                "instanceId": mysql_customer_collection.instanceId,
                                "instanceName": mysql_customer_collection.instanceName,
                                "databaseName": mysql_customer_collection.databaseName,
                                "_id": mysql_customer_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            },
                            {
                                "name": mongodb_product_collection.name,
                                "instanceId": mongodb_product_collection.instanceId,
                                "instanceName": mongodb_product_collection.instanceName,
                                "databaseName": mongodb_product_collection.databaseName,
                                "_id": mongodb_product_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            },
                            {
                                "name": mongodb_array_operation_collection.name,
                                "instanceId": mongodb_array_operation_collection.instanceId,
                                "instanceName": mongodb_array_operation_collection.instanceName,
                                "databaseName": mongodb_array_operation_collection.databaseName,
                                "_id": mongodb_array_operation_collection._id,
                                "schemaIsGenerated": true,
                                "isChangeHappenedInTable": true
                            }
                        ]
                    });
                    let allSchemasIds = [];
                    let fieldsObjForCustomerCollection = {};
                    let fieldsObjForProductsCollection = {};
                    let fieldsObjForArrayOperationCollection = {};

                    for (let item of getSchemas.body.data) {
                        for (let property of item.propertyItems) {
                            allSchemasIds.push(property._id);
                            if (property.instanceName === 'mysql_8') fieldsObjForCustomerCollection[property.name] = {allowRead: true, allowWrite: false};
                            if (property.instanceName === 'mongodb' &&  property.collectionName === 'products') {
                                fieldsObjForProductsCollection[property.name] = {allowRead: true, allowWrite: false};
                            }
                            if (property.instanceName === 'mongodb' &&  property.collectionName === 'array_operation_tests') {
                                fieldsObjForArrayOperationCollection[property.name] = {allowRead: true, allowWrite: true};
                                if (property.name === 'customer_id') fieldsObjForArrayOperationCollection[property.name] = {allowRead: true, allowWrite: false};
                                if (property.name === '[ages]') {
                                    for (let ob of property.items) {
                                        allSchemasIds.push(ob._id);
                                        fieldsObjForArrayOperationCollection["ages." + ob.name] = { allowRead: true, allowWrite: true };
                                        if (ob.name === "country_id") {
                                            allSchemasIds.pop();
                                            fieldsObjForArrayOperationCollection["ages." + ob.name] = { allowRead: false, allowWrite: false };
                                        }
                                    }
                                }
                            }
                        }
                    }
                    allSchemasIds.shift(); // use in test case 24_USERS_AND_PERMISSION > COMMON > 27  (ticket 389)
                    delete fieldsObjForCustomerCollection['customer_id']; // use in test case 24_USERS_AND_PERMISSION > COMMON > 27 (ticket 389)

                    // update the group with add instance>database>collection>APIs>Schema_fields
                    let mysql_inventory_db_name = mysql_inventory_db.db;
                    let mongodb_inventory_db_name = mongodb_inventory_db.db;
                    let mysql_customer_collection_name = mysql_customer_collection.name;
                    let mongodb_product_collection_name = mongodb_product_collection.name;
                    let mongodb_array_operation_collection_name = mongodb_array_operation_collection.name;
                    let mysql_inventory_db_id = mysql_inventory_db.db;
                    let mongodb_inventory_db_id = mongodb_inventory_db.db;
                    let mysql_customer_collection_id = mysql_customer_collection.name;
                    let mongodb_product_collection_id = mongodb_product_collection.name;
                    let mongodb_array_operation_collection_id = mongodb_array_operation_collection.name;
                    let updateBody = {
                        "_id": group_permission_id,
                        "user": userId,
                        "name": "group_permission",
                        "active": true,
                        "apis": {
                            [first_selected_instance.name]: {
                                [mysql_inventory_db_name]: {
                                    [mysql_customer_collection_name]: {
                                        // "SCHEMA_GET_ALL": true,
                                        // "SCHEMA_GET_BY_ID": true
                                    }
                                }
                            }
                        },
                        "fields": {
                            [first_selected_instance.name]: {
                                [mysql_inventory_db_name]: {
                                    [mysql_customer_collection_name]: fieldsObjForCustomerCollection
                                }
                            },
                            [second_selected_instance.name]: {
                                [mongodb_inventory_db_name]: {
                                    [mongodb_product_collection_name]: fieldsObjForProductsCollection,
                                    [mongodb_array_operation_collection_name]: fieldsObjForArrayOperationCollection
                                }
                            }
                        },
                        "functions": {},
                        "apisRegex": {
                            "allInstances": false,
                            "allDatabases": false,
                            "allCollections": false,
                            "allApis": false,
                            "allFields": false,
                            "allFunctions": false,
                            "allSystemApis": false
                        },
                        "queryParams": {
                            "instanceNames": [
                                first_selected_instance.name,
                                second_selected_instance.name
                            ],
                            "databaseNames": [
                                first_selected_instance.name +':' + mysql_inventory_db_id,
                                second_selected_instance.name +':' + mongodb_inventory_db_id
                            ],
                            "collectionNames": [
                                first_selected_instance.name + ':' + mysql_inventory_db_id + ':' + mysql_customer_collection_id,
                                second_selected_instance.name + ':' + mongodb_inventory_db_id + ':' + mongodb_product_collection_id,
                                second_selected_instance.name + ':' + mongodb_inventory_db_id + ':' + mongodb_array_operation_collection_id
                            ],
                            "supportedApiNames": allApisIds,
                            "fields": allSchemasIds,
                            "customApiNames": [],
                            "systemApiNames": [],
                            "webSocketEventNames": []
                        }
                    }
                    let updateGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id + "?select=_id",
                        method: "PUT",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: updateBody
                    })).body.data;

                    // get group which we updated above
                    let getUpdatedGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id,
                        headers: {authorization: "${ST.accessToken}"},
                        method: "GET"
                    })).body;
                    let gotFirstInstances = getUpdatedGroup.data.queryParams.instanceNames.includes(first_selected_instance.name);
                    let gotSecondInstances = getUpdatedGroup.data.queryParams.instanceNames.includes(second_selected_instance.name);
                    let gotFirstDatabase = getUpdatedGroup.data.queryParams.databaseNames.includes(first_selected_instance.name+':'+mysql_inventory_db_id);
                    let gotSecondDatabase = getUpdatedGroup.data.queryParams.databaseNames.includes(second_selected_instance.name+':'+mongodb_inventory_db_id);
                    let gotFirstCollection = getUpdatedGroup.data.queryParams.collectionNames.includes(first_selected_instance.name+':'+mysql_inventory_db_id+':'+mysql_customer_collection_id);
                    let gotSecondCollection = getUpdatedGroup.data.queryParams.collectionNames.includes(second_selected_instance.name+':'+mongodb_inventory_db_id+':'+mongodb_product_collection_id);
                    let gotSupportedApis = getUpdatedGroup.data.queryParams.supportedApiNames.length === allApisIds.length;
                    let gotFields = getUpdatedGroup.data.queryParams.fields.length === allSchemasIds.length;
                    return { updateGroup, gotFirstInstances, gotSecondInstances, gotFirstDatabase, gotSecondDatabase, gotFirstCollection, gotSecondCollection, gotSupportedApis, gotFields }
                }

                module.exports = main;
            `,
        };
    }

    3018() { // 24_USERS_AND_PERMISSION > (COMMON:17)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveGroupWithCustomApis',
                    label: 'saveGroupWithCustomApis',
                    path: '/saveGroupWithCustomApis',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let group_permission_id = g.req.body.group_permission_id;
                    let custom_api_list = g.req.body.custom_api_list;
                    let userId = g.req.body.user;
                    let customApisIds = [];
                    for (let item of custom_api_list) {
                        customApisIds.push(item.name);
                    }

                    // get group which we have to update
                    let getSelectedGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id,
                        headers: {authorization: "${ST.accessToken}"},
                        method: "GET"
                    })).body;
                    // Update group with include custom apis
                    let groupBody = {
                        user: userId,
                        active: true,
                        apis: getSelectedGroup.data.apis,
                        apisRegex: getSelectedGroup.data.apisRegex,
                        fields: getSelectedGroup.data.fields,
                        customApiNames: {
                            [customApisIds[0]]: true,
                            [customApisIds[1]]: true,
                            [customApisIds[2]]: true,
                            [customApisIds[3]]: true
                        },
                        name: getSelectedGroup.data.name,
                        queryParams: getSelectedGroup.data.queryParams,
                        _id: getSelectedGroup.data._id
                    }
                    groupBody.queryParams.customApiNames = customApisIds;
                    let updateGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id + "?select=_id",
                        method: "PUT",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: groupBody
                    })).body;

                    // get group which we updated above
                    let getUpdatedGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id,
                        headers: {authorization: "${ST.accessToken}"},
                        method: "GET"
                    })).body;
                    let gotCustomApis = getUpdatedGroup.data.queryParams.customApiNames.length === customApisIds.length;

                    return { updateGroup, gotCustomApis }
                }

                module.exports = main;
            `,
        };
    }

    3019() { // 24_USERS_AND_PERMISSION > (COMMON:19)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveGroupWithSystemApis',
                    label: 'saveGroupWithSystemApis',
                    path: '/saveGroupWithSystemApis',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    let group_permission_id = g.req.body.group_permission_id;
                    let system_api_list = g.req.body.system_api_list;
                    let userId = g.req.body.user;
                    let systemApisIds = [];
                    for (let item of system_api_list) {
                        systemApisIds.push(item.id);
                        if (system_api_list.indexOf(item) === 4) break;
                    }

                    // get group which we have to update
                    let getSelectedGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id,
                        headers: {authorization: "${ST.accessToken}"},
                        method: "GET"
                    })).body;
                    // Update group with include custom apis
                    let groupBody = {
                        user: userId,
                        active: true,
                        apis: getSelectedGroup.data.apis,
                        apisRegex: getSelectedGroup.data.apisRegex,
                        fields: getSelectedGroup.data.fields,
                        functions: getSelectedGroup.data.functions,
                        name: getSelectedGroup.data.name,
                        queryParams: getSelectedGroup.data.queryParams,
                        _id: getSelectedGroup.data._id
                    }
                    groupBody.queryParams.systemApiNames = systemApisIds;
                    let updateGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id + "?select=_id",
                        method: "PUT",
                        timeout: 700000,
                        headers: {authorization: "${ST.accessToken}"},
                        body: groupBody
                    })).body;

                    // get group which we updated above
                    let getUpdatedGroup = (await g.sys.system.callExternalApi({
                        url: "http://host.docker.internal:48246/api/sites/groups/" + group_permission_id,
                        headers: {authorization: "${ST.accessToken}"},
                        method: "GET"
                    })).body;
                    let gotSystemApis = getUpdatedGroup.data.queryParams.systemApiNames.length === systemApisIds.length;

                    return {updateGroup, gotSystemApis}
                }

                module.exports = main;
            `,
        };
    }

    3021() { // 19_CUSTOM_APIS > (COMMON:152)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveCustomApiVersionTest',
                    label: 'saveCustomApiVersionTest',
                    path: '/saveCustomApiVersionTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    return {hello: 'world'};
                }

                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'world' };}; module.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                    _id: '62b2cac3da617a47d88c3819',
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v1' };}; module.exports = main;",
                },
                {
                    name: 'v2',
                    version: '2.0.0',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v2' };}; module.exports = main;",
                },
                {
                    name: 'v3',
                    version: '3.0.0',
                    isActive: true,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v3' };}; module.exports = main;",
                },
            ],
        };
    }

    3022() { // 19_CUSTOM_APIS > (COMMON:154)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'saveCustomApiVersionTest',
                    label: 'saveCustomApiVersionTest',
                    path: '/saveCustomApiVersionTest',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';

                async function main(g: T.IAMGlobal) {
                    return {hello: 'world'};
                }

                module.exports = main;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'world' };}; module.exports = main;",
                    apiCodeStrJS: "\"use strict\";\r\nObject.defineProperty(exports, \"__esModule\", { value: true });\r\nasync function main(g) {\r\n    return { hello: 'world' };\r\n}\r\n;\r\nmodule.exports = main;",
                    isActive: false,
                    preHooks: [],
                    postHooks: [],
                    _id: '62b2cac3da617a47d88c3819',
                },
                {
                    name: 'v1',
                    version: '1.0.0',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v1' };}; module.exports = main;",
                },
                {
                    name: 'v2',
                    version: '2.0.0',
                    isActive: false,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v2' };}; module.exports = main;",
                },
                {
                    name: 'v3',
                    version: '3.0.0',
                    isActive: true,
                    apiCodeStr: "import * as T from 'types'; async function main(g: T.IAMGlobal) { return { hello: 'v3' };}; module.exports = main;",
                },
            ],
        };
    }

    3024() { // 22_UTILITY > (NEGATIVE_TESTING:11)
        return {
            name: 'NullUndefinedNaN',
            folderPath: 'utils/',
            user: '',
            // language=TypeScript
            utilityClassCode: `
                class NullUndefinedNaN {
                    getString() {
                        return "This is response from getString";
                    }

                    getNull() {
                        return null;
                    }

                    getUndefined() {
                        return undefined;
                    }

                    getNan() {
                        return NaN;
                    }
                }

                let temp = new NullUndefinedNaN();
                export = temp;
            `,
            versions: [
                {
                    version: '-1',
                    name: 'Original',
                    isActive: false,
                    apiCodeStr: 'class NullUndefinedNaN { getString() { return "This is response from getString";} getNull() { return null; } getUndefined() { return undefined; } getNan() { return NaN; } } let temp = new NullUndefinedNaN(); export = temp;',
                },
            ],
        };
    }

    3025() { // 22_UTILITY > (NEGATIVE_TESTING:12)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'useNullUndefinedNaNFromUtilityClass',
                    label: 'useNullUndefinedNaNFromUtilityClass',
                    path: '/useNullUndefinedNaNFromUtilityClass',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: [],
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                import * as reTest from 'utils/NullUndefinedNaN';

                async function main(g: T.IAMGlobal) {
                    let getString = reTest.getString();
                    let getNull = reTest.getNull();
                    let getUndefined = reTest.getUndefined();
                    let getNan = reTest.getNan();
                    return {getString, getNull, getUndefined, getNan};
                }

                module.exports = main;
            `,
        };
    }

    3029() { // 1_GET_BY_ID > (COMMON:24)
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

    3031() { // 36_WEB_SOCKET_TEST  > (OTHER:1)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'testWs',
                    label: 'testWs',
                    path: '/testWs',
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
                        collection: "customers"
                    });
                }
                module.exports = main;
            `,
        };
    }

    3032() { // 24_USERS_AND_PERMISSION  > (COMMON:32)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'notAccessibleByUser',
                    label: 'notAccessibleByUser',
                    path: '/notAccessibleByUser',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    return {'hello':"world"};
                }
                module.exports = main;
            `,
        };
    }

    3033() { // 24_USERS_AND_PERMISSION  > (COMMON:36)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'userDoesNotHaveCollectionPermission',
                    label: 'userDoesNotHaveCollectionPermission',
                    path: '/userDoesNotHaveCollectionPermission',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let ttoken = await g.sys.system.getToken({
                        u: "pako",
                        p: "pako"
                    });

                    let collectionError = await g.sys.db.getAll({
                        instance: "mysql_8",
                        collection: "products",
                        database: "inventory",
                        headers: {'x-am-authorization': ttoken.token}
                    }, true);

                    let apiError = await g.sys.db.getById({
                        instance: "mysql_8",
                        collection: "customers",
                        database: "inventory",
                        id: 1,
                        headers: { 'x-am-authorization': ttoken.token }
                    },true);

                    let fieldError = await g.sys.db.getAll({
                        instance: "mysql_8",
                        collection: "customers",
                        database: "inventory",
                        headers: {'x-am-authorization': ttoken.token}
                    }, true);

                    let databaseError = await g.sys.db.gen.getAllGen({
                        instance: "mongodb",
                        collection: "aipl_contacts",
                        database: "addin_db",
                        headers: { 'x-am-authorization': ttoken.token }
                    },true);

                    let instanceError = await g.sys.db.getAll({
                        instance: "mariadb",
                        collection: "customers",
                        database: "inventory",
                        headers: {'x-am-authorization': ttoken.token}
                    }, true);

                    return {instanceError,collectionError,apiError,databaseError,fieldError}
                }
                module.exports = main;
            `,
        };
    }

    3034() { // 19_CUSTOM_APIS  > (COMMON:158)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'encrypt_decrypt_hash_check',
                    label: 'encrypt_decrypt_hash_check',
                    path: '/encrypt_decrypt_hash_check',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let ss = "BHAVESH";
                    let encryptData = await g.sys.system.encrypt(ss);
                    let decryptData = await g.sys.system.decrypt(encryptData);
                    let hash = await g.sys.system.hash(ss);
                    return { encryptData, decryptData, hash };
                }
                module.exports = main;
            `,
        };
    }

    3035() { // 19_CUSTOM_APIS  > (COMMON:160)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'encryptAndDecryptAllDataTypes',
                    label: 'encryptAndDecryptAllDataTypes',
                    path: '/encryptAndDecryptAllDataTypes',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let encryptArray = await g.sys.system.encrypt(['Bhavesh', 'Mayur']);
                    let decryptArray = await g.sys.system.decrypt(encryptArray);
                    let encryptString = await g.sys.system.encrypt('Bhavesh');
                    let decryptString = await g.sys.system.decrypt(encryptString);
                    let encryptObject = await g.sys.system.encrypt({ hello: 'world' });
                    let decryptObject = await g.sys.system.decrypt(encryptObject);
                    let encryptNumber = await g.sys.system.encrypt(10);
                    let decryptNumber = await g.sys.system.decrypt(encryptNumber);
                    let encryptBoolean = await g.sys.system.encrypt(true);
                    let decryptBoolean = await g.sys.system.decrypt(encryptBoolean);
                    return { encryptArray, encryptString,encryptObject, encryptNumber, encryptBoolean,
                        decryptArray, decryptString, decryptObject, decryptNumber, decryptBoolean };
                }
                module.exports = main;
            `,
        };
    }

    3036() { // 19_CUSTOM_APIS  > (COMMON:162)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'hashAllDataTypes',
                    label: 'hashAllDataTypes',
                    path: '/hashAllDataTypes',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let hashArray = await g.sys.system.hash(['Bhavesh', 'Mayur']);
                    let hashString = await g.sys.system.hash('Bhavesh');
                    let hashObject = await g.sys.system.hash({ hello: 'world' });
                    let hashNumber = await g.sys.system.hash(10);
                    let hashBoolean = await g.sys.system.hash(true);
                    return { hashArray, hashString, hashObject, hashNumber, hashBoolean };
                }
                module.exports = main;
            `,
        };
    }

    3037() { // 19_CUSTOM_APIS  > (COMMON:164)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'encryptNegative',
                    label: 'encryptNegative',
                    path: '/encryptNegative',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let encryptEmptyObject = await g.sys.system.encrypt({'data':{}});
                    let decryptEmptyObject = await g.sys.system.decrypt(encryptEmptyObject);
                    let encryptEmptyArray = await g.sys.system.encrypt({'data':[]});
                    let decryptEmptyArray = await g.sys.system.decrypt(encryptEmptyArray);
                    let encryptEmptyString = await g.sys.system.encrypt({'data':''});
                    let decryptEmptyString = await g.sys.system.decrypt(encryptEmptyString);
                    let encryptNull = await g.sys.system.encrypt({'data':null});
                    let decryptNull = await g.sys.system.decrypt(encryptNull);
                    let encryptUndefined = await g.sys.system.encrypt({'data':undefined});
                    let decryptUndefined = await g.sys.system.decrypt(encryptUndefined);
                    let encryptNaN = await g.sys.system.encrypt({'data':NaN});
                    let decryptNaN = await g.sys.system.decrypt(encryptNaN);
                    return {
                        encryptEmptyObject, decryptEmptyObject,
                        encryptEmptyArray, decryptEmptyArray,
                        encryptEmptyString, decryptEmptyString,
                        encryptNull, decryptNull,
                        encryptUndefined, decryptUndefined,
                        encryptNaN, decryptNaN
                    };
                }
                module.exports = main;
            `,
        };
    }

    3038() { // 19_CUSTOM_APIS  > (COMMON:166)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'decryptNegative',
                    label: 'decryptNegative',
                    path: '/decryptNegative',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let decryptString, decryptNull, decryptUndefined, decryptNaN, decryptEmptyArray, decryptEmptyObject;
                    try {decryptString = await g.sys.system.decrypt("");}
                    catch (e) {decryptString = e;}
                    try {decryptNull = await g.sys.system.decrypt(null);}
                    catch (e) {decryptNull = e;}
                    try {decryptUndefined = await g.sys.system.decrypt(undefined);}
                    catch (e) {decryptUndefined = e;}
                    try {decryptNaN = await g.sys.system.decrypt(NaN);}
                    catch (e) {decryptNaN = e;}
                    try {decryptEmptyArray = await g.sys.system.decrypt([]);}
                    catch (e) {decryptEmptyArray = e;}
                    try {decryptEmptyObject = await g.sys.system.decrypt({});}
                    catch (e) {decryptEmptyObject = e;}
                    return {
                        decryptString, decryptNull, decryptUndefined, decryptNaN, decryptEmptyArray, decryptEmptyObject
                    };
                }
                module.exports = main;
            `,
        };
    }

    3039() { // 19_CUSTOM_APIS  > (COMMON:168)
        return <ICustomApi_P>{
            apiDocs: '',
            functionBasicInfo: `
                import * as T from 'types';
                let customApi: T.ICustomApiSettingsTypes = {
                    name: 'hashNegative',
                    label: 'hashNegative',
                    path: '/hashNegative',
                    enableCaching: false,
                    requestMethod: T.ERequestMethod.POST,
                    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                    authProviders: []
                };module.exports = customApi;`,
            // language=JavaScript
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    let hashString = await g.sys.system.hash("");
                    let hashNull = await g.sys.system.hash(null);
                    let hashUndefined = await g.sys.system.hash(undefined);
                    let hashNaN = await g.sys.system.hash(NaN);
                    let hashEmptyArray = await g.sys.system.hash([]);
                    let hashEmptyObject = await g.sys.system.hash({});
                    return {hashString,hashNull,hashUndefined,hashNaN,hashEmptyArray,hashEmptyObject};
                }
                module.exports = main;
            `,
        };
    }

    3023() { // 3_BULK_INSERT_POST > (COMMON:32)
        return {
            customer_id: 401,
            product_id: 4,
            pincode: 89546,
            shipping_id: 789,
        };
    }
}

const temp = new Body3();
export default temp;
