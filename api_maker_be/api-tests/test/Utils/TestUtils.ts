import { expect as Expect } from 'chai';
import * as CryptoJS from 'crypto-js';
import * as fs from 'fs';
import * as _ from 'lodash';
import * as undici from 'undici/index.js';
import { EValidationDataType } from '../../src/app/enums/EValidationDataType';
import { EBackendType } from '../../src/app/enums/shared/EBackendType';
import SettingsModule from '../../Settings';
import SettingsTestModule from '../../SettingsTest';
import { EModelApiPaths } from '../../src/app/enums/shared/EAPIId';
import { IApiUser } from '../../src/app/interfaces/shared/models/IApiUser';
import { ICustomApi } from '../../src/app/interfaces/shared/models/ICustomApi';
import { IGroup } from '../../src/app/interfaces/shared/models/IGroup';
import { IInstance } from '../../src/app/interfaces/shared/models/IInstance';
import { ISchema, ISchemaOverride } from '../../src/app/interfaces/shared/models/ISchema';
import { ISecret } from '../../src/app/interfaces/shared/models/ISecret';
import { IUser } from '../../src/app/interfaces/shared/models/IUser';
import { IMongoSchemaRes } from '../../src/app/interfaces/shared/plugins/mongodb-schema/IMongoSchemaRes';
import { EApiPaths, EHeader, ERequestMethod, IAPIResponse, IDataValidation } from '../../src/assets/schema-types/types';
import { ISheetFormat, ISheetSettings, ISheetTab, ISheetTestRow } from '../interfaces/ISheetFormat';
import { ITestApiResFormat } from '../interfaces/ITestApiResFormat';
import { ITestGlobals } from '../interfaces/ITestGlobals';
import SitesApiService from '../services/SitesApiService';
import PanelChannel from './PanelChannel';
import DATABASES from './Databases';

/**
 * The code snippets of the test sheets (Body, PreHook, Validate, PostHook) are eval()'d inside this module and refer to
 * `S` and `ST` by name. Under Node, TypeScript's CommonJS emit rewrites a default import binding (`ST.x` becomes
 * `SettingsTest_1.default.x`), so the names the snippets need have to be real local variables of this module.
 */
const S = SettingsModule;
const ST = SettingsTestModule;

class TestUtils {
    public isLoaded: boolean = true;
    temp = {}; // it will be used in side test. Please remove key in post hook of test.
    cleanupFun: Function;

    constructor() {
        // eslint-disable-next-line n/handle-callback-err
        process.on('unhandledRejection', (error, promise) => {
            try {
                this.cleanupFun();
            } catch (e) {
                S.logger.error(e.message);
                S.logger.error('Your excel sheet settings might have issue. Please check.');
            }
        });
    }

    async setAllDatabases() {
        S.logger.log('[START] : DB setup started.');
        const start = Date.now();
        await this.cleanAllDatabases(); // First clean all dbs and after then set all.

        await Promise.allSettled(_.compact([
            ST.runTestCaseFor.mongodb ? ST.ML.m.MongodbTestDataUtils.setFullDatabase() : null,
            ST.runTestCaseFor.mysql_8 ? ST.ML.m.MysqlMariaTestDataUtils.setFullDatabase('mysql') : null,
            ST.runTestCaseFor.mariadb ? ST.ML.m.MysqlMariaTestDataUtils.setFullDatabase('maria') : null,
            ST.runTestCaseFor.postgresql ? ST.ML.m.PostgreSqlTestDataUtils.setFullDatabase() : null,
        ]));
        S.ML.m.GeneralUtils.printDiff('[END]   : DB setup done in       ', start, Date.now());
    }

    async cleanAllDatabases() {
        const arr: Promise<any>[] = [
            ST.ML.m.MongodbTestDataUtils.cleanFullDatabase(),
            ST.ML.m.MysqlMariaTestDataUtils.cleanFullDatabase('mysql'),
            ST.ML.m.MysqlMariaTestDataUtils.cleanFullDatabase('maria'),
            ST.ML.m.PostgreSqlTestDataUtils.cleanFullDatabase(),
        ];
        await Promise.allSettled(arr);
    }

    async createTestAdminUser(testUser?): Promise<IUser> {
        const testAdminUserJson: IUser = S.resolveJson5(testUser || ST.json.test_admin_user);
        const dbUsers: IUser[] = <any>await SitesApiService.findAdminUserByEmail(testAdminUserJson.email);
        const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecretAM();
        for (const dbUser of dbUsers) {
            const deletedUser: IUser = await SitesApiService.deleteById('users', dbUser._id);
            S.logger.log(`Old test user deleted: ${deletedUser._id}`);
        }

        // encrypt pass with JWT so, BE will decrypt it and again encrypt it and save in db.
        testAdminUserJson.password = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(testAdminUserJson.password, communicationSecret);
        testAdminUserJson.skipDefaultCreation = true;
        return await SitesApiService.createAdminUser(testAdminUserJson);
    }

    async loadAllInstances(adminUser: IUser, secret: ISecret) {
        const testAdminUserJson: IInstance[] = S.resolveJson5(ST.json.test_instances);
        for (const item of testAdminUserJson) item.user = <any>adminUser._id;
        const instances = await SitesApiService.createInstances(testAdminUserJson);

        const testCustomApiSleepTime: ICustomApi = S.resolveJson5(ST.json.test_custom_api_sleepTime);
        testCustomApiSleepTime.user = <any>adminUser._id;
        ST.g.sleepTimeCustomApi = await SitesApiService.createCustomApi(testCustomApiSleepTime);

        ST.g.instances.mysql_8 = _.find(instances, { name: ST.instanceNames.mysql_8 });
        // ST.g.instances.mysql_5 = _.find(instances, {name: ST.instanceNames.mysql_5});
        ST.g.instances.mariadb = _.find(instances, { name: ST.instanceNames.mariadb });
        ST.g.instances.postgresql = _.find(instances, { name: ST.instanceNames.postgresql });
        ST.g.instances.mongodb = _.find(instances, { name: ST.instanceNames.mongodb });

        // for test cases make array of generated instances
        ST.g.testUserGeneratedInstances = [ST.g.instances.mysql_8, ST.g.instances.mariadb, ST.g.instances.postgresql, ST.g.instances.mongodb];
        for (const instance of ST.g.testUserGeneratedInstances) instance.secret = secret;

        ST.setMongooseConnection(await S.ML.m.MongooseUtils.connect(ST.mongooseModelConnectionString, false, false, 'main database from testing'));
    }

    async createTestApiUser(adminUser: IUser, group: IGroup, group2: IGroup, group3: IGroup): Promise<IApiUser> {
        const testApiUserJson: IApiUser = S.resolveJson5(ST.json.test_api_user);
        testApiUserJson.user = <any>adminUser._id;
        testApiUserJson.groupNames = [<any>group.name, group2.name, group3.name];

        // const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecret(EBackendType.AM, S);
        // testApiUserJson.password = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(testApiUserJson.password, communicationSecret);
        testApiUserJson.enablePasswordPath = true;
        testApiUserJson.apiUserPasswordPath = 'common.apiUserPasswords.default';

        return await SitesApiService.createApiUser(testApiUserJson);
    }

    async createTestSecret(adminUser: IUser): Promise<ISecret> {
        const testApiUserJson: ISecret = S.resolveJson5(ST.json.test_api_secret);
        const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecretAM();
        testApiUserJson.user = <any>adminUser._id;
        testApiUserJson.name = 'S3 Service';
        testApiUserJson.isDefault = true;
        testApiUserJson.keysCode = `
                                import * as T from 'types';
                                declare let module: any;
                                let Secret: T.ISecretType = {
                                    common: {
                                        productInsertionFee: 10,
                                        encryptionAlgorithm: "AES",
                                        secret: 'password',

                                        encryptionAlgorithmFETransfer: "AES",
                                        secretFETransfer: 'password_fe_transfer',
                                        feTransferDataValidityInSeconds: 15,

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
                                    },
                                    colCustomersAuthTokenInfo: ['customers_token'],
                                    amAndAMDBAuthTokenInfo: ['customers_token'],
                                    "decimal": {
                                        "1.0.0": {
                                            "one": "Ek"
                                        },
                                        "13.0.0": {
                                            "thirteen": "ter"
                                        },
                                        "14.0.0": "fourteen",
                                    },
                                }
                                module.exports = Secret;
        `;
        testApiUserJson.keysCode = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(testApiUserJson.keysCode, communicationSecret);
        ST.g.secretS3KeysCode = testApiUserJson.keysCode; // for test case 41_GIT_TESTS>TICKET_582>1
        return await SitesApiService.createTestSecret(testApiUserJson);
    }

    async createTestSecretOne(adminUser: IUser): Promise<ISecret> {
        const testApiUserJson: ISecret = S.resolveJson5(ST.json.test_api_secret);
        const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecretAM();
        testApiUserJson.user = <any>adminUser._id;
        testApiUserJson.name = 'One_Secret';
        testApiUserJson.isDefault = false;
        testApiUserJson.keysCode = `
                                import * as T from 'types';
                                declare let module: any;
                                let Secret: T.ISecretType = {
                                    common: {
                                        productInsertionFee: 10,
                                        encryptionAlgorithm: "AES",
                                        secret: 'password',

                                        encryptionAlgorithmFETransfer: "AES",
                                        secretFETransfer: 'password_fe_transfer',
                                        feTransferDataValidityInSeconds: 15,

                                        nonce: 'my-nonce',
                                        hashingAlgorithm: 'SHA256',
                                        authProviders: ['customers_token'],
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
                                    },
                                }
                                module.exports = Secret;
        `;
        testApiUserJson.keysCode = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(testApiUserJson.keysCode, communicationSecret);
        return await SitesApiService.createTestSecret(testApiUserJson);
    }

    async createTestSecretTwo(adminUser: IUser): Promise<ISecret> {
        const testApiUserJson: ISecret = S.resolveJson5(ST.json.test_api_secret);
        const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecretAM();
        testApiUserJson.user = <any>adminUser._id;
        testApiUserJson.name = 'Two_Secret';
        testApiUserJson.isDefault = false;
        testApiUserJson.keysCode = `
                                import * as T from 'types';
                                declare let module: any;
                                let Secret: T.ISecretType = {
                                    common: {
                                        productInsertionFee: 10,
                                        encryptionAlgorithm: "AES",
                                        secret: 'password',

                                        encryptionAlgorithmFETransfer: "AES",
                                        secretFETransfer: 'password_fe_transfer',
                                        feTransferDataValidityInSeconds: 15,

                                        nonce: 'my-nonce',
                                        hashingAlgorithm: 'SHA256',
                                        authProviders: ['customers_token', 'aws_test_provider', 'google_test_provider', 'azure_test_provider'],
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
                                    },
                                }
                                module.exports = Secret;
        `;
        testApiUserJson.keysCode = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(testApiUserJson.keysCode, communicationSecret);
        return await SitesApiService.createTestSecret(testApiUserJson);
    }

    /**
     * Do not remove beType from this function as it is used in test cases.
     */
    getEncryptedStringJwtSecret(data: string, beType: EBackendType) { // used in test cases
        const communicationSecret = beType === EBackendType.AM ? S.ML.m.GeneralUtils.getCommunicationSecretAM() : null;
        return S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(data, communicationSecret);
    }

    async createDbTokenGenerators(adminUser: IUser) {
        await SitesApiService.deleteTokenGeneratorsByUser(adminUser._id.toString());
        const generators: any[] = S.resolveJson5(ST.json.test_db_token_generators);
        for (const gen of generators) {
            gen.user = adminUser._id;
        }
        return await Promise.all(generators.map(gen => SitesApiService.createTokenGenerator(gen)));
    }

    async createTestGroupFullPermission() {
        return await this.createTestGroup(ST.g.adminUser, 'FullPermissionGroup', true);
    }

    async createTestGroupFullPermission2() {
        return await this.createTestGroup(ST.g.adminUser, 'FullPermissionGroup2', true);
    }

    async createTestGroupPartialPermission() {
        return await this.createTestGroup(ST.g.adminUser, 'PartialPermission', false);
    }

    async createTestGroupNotPermission() {
        return await this.createTestGroupNoPermission(ST.g.adminUser, 'notPermission', false);
    }

    async createTestGroup(adminUser: IUser, groupName, allCollectionsPermission: boolean): Promise<IGroup> {
        const groupJson: IGroup = S.resolveJson5(ST.json.test_group);
        groupJson.user = <any>adminUser._id;
        groupJson.name = groupName;
        groupJson.apisRegex = {
            allInstances: true,
            allDatabases: true,
            allCollections: true,
            allInstanceApis: true,
            allFields: true,
            allCustomApis: true,
            allSystemApis: true,
            allEvents: true,
            allSchedulers: true,
            allWebSocketEvents: true,
        };
        groupJson.apisRegex.allCollections = allCollectionsPermission;
        return await SitesApiService.createGroup(groupJson);
    }

    async createTestGroupNoPermission(adminUser: IUser, groupName, allCollectionsPermission: boolean): Promise<IGroup> {
        const groupJson: IGroup = S.resolveJson5(ST.json.test_group);
        groupJson.user = <any>adminUser._id;
        groupJson.name = groupName;
        groupJson.apisRegex = {
            allInstances: false,
            allDatabases: false,
            allCollections: false,
            allInstanceApis: false,
            allFields: false,
            allCustomApis: false,
            allSystemApis: false,
            allEvents: false,
            allSchedulers: false,
            allWebSocketEvents: false,
        };
        return await SitesApiService.createGroup(groupJson);
    }

    async createGitDevAccounts() {
        const usersObjectArray = S.resolveJson5(ST.json.test_git_dev_users);
        for (const obj of usersObjectArray) {
            obj.user = ST.g.adminUserJohn._id;
            const communicationSecret = S.ML.m.GeneralUtils.getCommunicationSecretAM();
            obj.password = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(obj.password, communicationSecret);
            const savedUser = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}${EModelApiPaths.USERS}`, undefined, undefined, undefined, obj, undefined, undefined, false, true);
            if (savedUser.name === 'Danny') ST.g.devAccountDanny = savedUser;
            else ST.g.devAccountKevin = savedUser;
            await ST.ML.m.TestUtils.createTestSecret(savedUser);
        }
    }

    runSheetTest(it, sheetSettings: ISheetSettings, tab: ISheetTab, test: ISheetTestRow, cleanupFun: Function) { // this function can not be async,
        this.cleanupFun = cleanupFun;
        if (!test.Id || test.Id === 'SKIP') return; // row might be empty to write some documentations

        // to run specific test from settings
        if (sheetSettings && sheetSettings.run) {
            if (!sheetSettings.run[tab.id]) return;
            else {
                // tab name is present in settings.
                if (Array.isArray(sheetSettings.run[tab.id]) && sheetSettings.run[tab.id].length === 0) {
                    // run all test cases.
                } else {
                    if (sheetSettings.run[tab.id].indexOf(test.Id.toString()) === -1) return;
                }
            }
        }

        const JSON5 = require('json5');

        if (!ST.runTestCaseFor[tab.tabSettings.ins]) return;

        it(` ${test.Id}. ${test.TestName}`, async () => {
            test.startTime = Date.now();

            if (test.TestName.startsWith('SLEEP')) {
                const nameArr = test.TestName.split(' ');
                S.logger.log(test.TestName);
                // eslint-disable-next-line promise/param-names
                await new Promise(r => setTimeout(r, Number(nameArr[1])));
                return;
            }

            let resp: ITestApiResFormat<any>;
            let respHeaders; // it will be used in test cases only.
            const expect = Expect; // it will be used in test cases only.
            try {
                const testGlobals: ITestGlobals = <any>{};

                this.initTestGlobals(sheetSettings, tab, test, testGlobals);

                const params = test.Params || '';
                const queryAsStr = test.QueryParamsStr || '';
                // QueryParams / Body / Headers are already parsed objects when loaded from .ts files.
                // For legacy Excel path they are strings — handle both.
                let query = (test.QueryParams && typeof test.QueryParams === 'string') ? JSON5.parse(test.QueryParams) : (test.QueryParams || {});
                let body = null;
                body = (() => {
                    if (!test.Body) return {};
                    if (typeof test.Body !== 'string') return test.Body; // already an object
                    try {
                        return JSON5.parse(test.Body);
                    } catch (e) {
                        try {
                            // eslint-disable-next-line no-eval
                            return eval(test.Body);
                        } catch (evalErr) {
                            // A module of bodies which can not be loaded is no text to send.
                            if (test.Body.trimStart().startsWith('require(')) throw evalErr;
                            return test.Body;
                        }
                    }
                })();

                if (test.StatusCode) test.StatusCode = <any>parseInt(test.StatusCode);
                if (test.ErrorsCount) test.ErrorsCount = <any>parseInt(test.ErrorsCount);
                if (test.DataCount) test.DataCount = <any>parseInt(test.DataCount);
                if (test.Success) test.Success = <any>S.ML.m.GeneralUtils.convertStringToBoolean(test.Success);
                if (queryAsStr) query = {}; // ignore query if we have queryAsStr
                let finalUrl = testGlobals.urlBase + params + (queryAsStr ? `${queryAsStr.startsWith('?') ? queryAsStr : `?${queryAsStr}`}` : '');
                if (test.Url) finalUrl = this.getUrlFromUrlProperty(test.Url.trim()) + params;
                if (test.Headers && typeof test.Headers === 'string') test.Headers = <any>JSON5.parse(test.Headers);
                else if (!test.Headers) test.Headers = {};

                // check pre hook
                // const reset = this.resetData.bind(this); // it will be used in user scripts.
                if (test.PreHook) {
                    // eslint-disable-next-line no-eval
                    await eval(`(async () => { ${test.PreHook} })();`); // direct eval, so the script keeps access to finalUrl, body, query, test...
                }

                // await S.ML.m.DockerUtils.performOperationOnContainerByName(S.ML.m.DH.docker, 'Mysql8', 'stop');

                // collect data for printing purpose
                test.finalUrl = finalUrl;
                test.finalQuery = query;
                test.finalBody = body;
                test.testGlobals = testGlobals;

                // validate // RetryTillMillis repeats the call until it passes, for the few things which have no
                // completion signal to wait on (a cron scheduler doing its next run).
                const retryTill = Date.now() + (Number(test.RetryTillMillis) || 0);
                // eslint-disable-next-line no-constant-condition
                while (true) {
                    try {
                        const tempObj = <any>await this.hitAPIForTestingOnly<any[]>(test, testGlobals.method, testGlobals.token, finalUrl, query, body);
                        resp = tempObj.resp;
                        // if (test.Id == '54') S.logger.log(JSON.parse(JSON.stringify(resp)));
                        respHeaders = tempObj.headers;

                        test.resp = resp;
                        if (test.StatusCode) expect(resp?.httpStatus).equals(test.StatusCode);
                        if (test.Success === true || test.Success === false) expect(resp?.success).equals(test.Success);
                        if (test.Validate) {
                            // eslint-disable-next-line no-eval
                            await eval(`(async () => { ${test.Validate} })();`);
                        }
                        if (test.ValidateEachItem && test.ValidateEachItem.trim()) {
                            for (const item of resp?.data || []) {
                                // eslint-disable-next-line no-eval
                                await eval(`(async () => { ${test.ValidateEachItem} })();`);
                            }
                        }
                        if (test.ErrorsCount) expect(resp?.errors.length).equals(test.ErrorsCount);
                        if (test.DataCount) expect(resp?.data.length).equals(test.DataCount);
                        break;
                    } catch (e) {
                        if (Date.now() >= retryTill) throw e;
                        await S.ML.m.GeneralUtils.sleep(200);
                    }
                }

                // check post hook
                if (test.PostHook) {
                    // eslint-disable-next-line no-eval
                    await eval(`(async () => { ${test.PostHook} })();`);
                }
            } catch (e) {
                this.printTestInfo(e, test);
                S.logger.log(e);
                await cleanupFun();
                // AM_TEST_KEEP_GOING=1 runs the remaining tests too, so one run lists every failing test (mocha prints them at its end).
                if (process.env.AM_TEST_KEEP_GOING !== '1') {
                    setTimeout(() => {
                        process.exit(1); // no need to continue, if test case fails.
                    });
                }
                throw e;
            }
        });
    }

    printTestInfo(e, test: ISheetTestRow) {
        console.log('\n\n\n\n');
        console.log(`---------------------------------------------- Test Printing Start ----------------------------------------------`);
        this.printLine('Time taken', `${(Date.now() - test.startTime) / 1000}s`, 'red');
        this.printLine('Id | Name', `${test.Id} | ${test.TestName}`, 'red');
        this.printLine('Error', e.message, 'red');
        this.printLine('Final URL', `${test.testGlobals.method} ${test.finalUrl}`);
        if (!S.ML.m.SGeneralUtils.isEmpty(test.Headers)) this.printLine('Headers', '\n' + JSON.stringify(test.Headers, null, 4) + '\n');
        if (!S.ML.m.SGeneralUtils.isEmpty(test.finalQuery)) this.printLine('Query', '\n' + JSON.stringify(test.finalQuery, null, 4) + '\n');
        if (!S.ML.m.SGeneralUtils.isEmpty(test.finalBody)) this.printLine('Request Body', '\n' + JSON.stringify(test.finalBody, null, 4) + '\n', 'magenta');

        if (!S.ML.m.SGeneralUtils.isEmpty(test.PreHook)) this.printLine('Pre Hook', '\n' + test.PreHook + '\n');
        this.printLine('Validate', '\n' + test.Validate + '\n');
        if (!S.ML.m.SGeneralUtils.isEmpty(test.ValidateEachItem)) this.printLine('Validate Each', '\n' + test.ValidateEachItem + '\n');
        if (!S.ML.m.SGeneralUtils.isEmpty(test.PostHook)) this.printLine('Post Hook', '\n' + test.PostHook + '\n');
        this.printLine('API Response', '\n' + JSON.stringify(test.resp, null, 4) + '\n', 'cyan');
        console.log(`---------------------------------------------- Test Printing End   ----------------------------------------------`);
        console.log('\n\n\n\n');

        console.log(`---------------------------------------------- Debug Help Start ----------------------------------------------`);
        this.printLine('MongoDB', `${ST.g.instances.mongodb._id}`, 'cyan');
        this.printLine('MySQL 8', `${ST.g.instances.mysql_8._id}`, 'cyan');
        this.printLine('Maria DB', `${ST.g.instances.mariadb._id}`, 'cyan');
        this.printLine('Postgresql', `${ST.g.instances.postgresql._id}`, 'cyan');
        console.log(`---------------------------------------------- Debug Help End ------------------------------------------------`);
        console.log('\n\n\n\n');
    }

    private printLine(title: string, content: string, contentColor?: string) {
        const colors = require('colors/safe');
        console.info(`${colors.green(_.padEnd(title, 18))} : ${colors[contentColor || 'yellow'](content)}`);
    }

    async hitAPIForTestingOnly<T>(test: ISheetTestRow, method: undici.Dispatcher.HttpMethod, token: string, testUrl: string, query?: any, body?: any): Promise<ITestApiResFormat<T>> {
        try {
            const timeout = S.ML.m.UndiciUtils.DEFAULT_UNDICI_TIMEOUT;
            const headers = S.ML.m.UndiciUtils.getHeadersForUndici(undefined, test.Headers);
            if (token) headers[EHeader.AUTHORIZATION_AM] = token;
            if (test.Headers && test.Headers[EHeader.NO_COMPRESSION_STD]) headers[EHeader.NO_COMPRESSION_STD] = test.Headers[EHeader.NO_COMPRESSION_STD];
            headers[EHeader.AUTHORIZATION] = ST.accessToken;
            if (test.Headers && test.Headers[EHeader.AUTHORIZATION] === '') headers[EHeader.AUTHORIZATION] = null; // required in 27_OTHERS >> COMMON >> 122
            // A row which asks as a person of the admin panel carries the token of that person (its login), which a
            // pre hook gives it : the pages which answer for the person who asks need one (52_ADMIN_PAGES).
            if (test.AuthorizationOfRow) headers[EHeader.AUTHORIZATION] = test.AuthorizationOfRow;
            // Events, web socket events and logs are handled after the response of the previous call is written. This
            // makes the backend finish all of that before running this call, so no test has to sleep and hope.
            headers[EHeader.WAIT_BACKGROUND_TASKS] = 'true';
            test.Headers = headers; // these are final headers, so we can print in logs.
            // `x-am-meta` is answered to the admin panel only : a row which asks for it is sent as the page of API
            // testing of the panel sends its calls, inside the encrypted channel of the panel (with the token above),
            // unless it is about any other caller.
            const resp: undici.Dispatcher.ResponseData = [true, 'true'].includes(headers[EHeader.META]) && !test.OutsideThePanel
                ? <any>await this.hitAPIAsThePanel(method, testUrl, headers, query, body, timeout)
                : await S.ML.m.UndiciUtils.hitCommonUndiciApi(<any>method.toUpperCase(), testUrl, headers, undefined, undefined, body, query, timeout, true, true);

            const returnObj: ITestApiResFormat<T> = <any>resp.body;
            if (typeof returnObj === 'object') { // for text & xml type of response it will be string
                returnObj.httpStatus = resp.statusCode;
                returnObj.headers = resp.headers;
            }
            return <any>{
                resp: returnObj,
                headers: resp.headers,
            };
        } catch (e) {
            throw e;
        }
    }

    /** A call sent as the page of API testing of the admin panel sends it : inside the encrypted channel of the panel. */
    async hitAPIAsThePanel(method: string, testUrl: string, headers: any, query: any, body: any, timeout: number) {
        let fullUrl = testUrl;
        if (!S.ML.m.SGeneralUtils.isEmpty(query)) fullUrl += '?' + new URLSearchParams(S.ML.m.UndiciUtils.stringifyObjectsForQueryParams(query)).toString();
        return PanelChannel.send(method, fullUrl, headers, body ? JSON.stringify(body) : '{}', timeout);
    }

    // do not remove this method. It is used in test case.
    getInstanceIdForTestCase(tab: ISheetTab, sheetSettings: ISheetSettings) {
        return ST.g.instances[tab.tabSettings.ins || sheetSettings.ins]._id;
    }

    // do not remove this method. It is used in test case.
    getInstanceNameForTestCase(tab: ISheetTab, sheetSettings: ISheetSettings) {
        return ST.g.instances[tab.tabSettings.ins || sheetSettings.ins].name;
    }

    // do not remove this method. It is used in test case.
    getDatabaseNameForTestCase(tab: ISheetTab, sheetSettings: ISheetSettings) {
        return tab.tabSettings.db || sheetSettings.db;
    }

    // do not remove this method. It is used in test case.
    getCollectionNameForTestCase(test: ISheetTestRow, tab: ISheetTab, sheetSettings: ISheetSettings) {
        const colName = test.Collection || tab.tabSettings.col || sheetSettings.col;
        if (tab.tabSettings.ins === ST.g.instances.postgresql.name) return ST.tables.public[colName];
        else return ST.tables[colName];
    }

    getEncryptedData(data) {
        return CryptoJS.AES.encrypt(JSON.stringify(data), 'password_fe_transfer').toString();
    }

    ges(data) { // getEncryptedDataEncodeURIComponent  used for test cases
        return encodeURIComponent(CryptoJS.AES.encrypt(data, 'password_fe_transfer').toString());
    }

    async resetData(ins: string, db: string) {
        // S.logger.log(`Reset : ${ins} & ${db}`);
        if (ins === ST.instanceNames.mongodb) await ST.ML.m.MongodbTestDataUtils.cleanSpecificDatabase(db);
        else if (ins === ST.instanceNames.mysql_8) await ST.ML.m.MysqlMariaTestDataUtils.cleanSpecificDatabase('mysql', db);
        else if (ins === ST.instanceNames.mariadb) await ST.ML.m.MysqlMariaTestDataUtils.cleanSpecificDatabase('maria', db);
        else if (ins === ST.instanceNames.postgresql) await ST.ML.m.PostgreSqlTestDataUtils.cleanSpecificDatabase(db);
        else throw new Error('Invalid instance name found in reset script.');
    }

    // do not rename this method, it might be used in excel sheet
    async generateSchemaAndSaveOrUpdate(adminUser: IUser, instance: IInstance, databaseName: string, collectionName: string, overrides: ISchemaOverride[], validations: IDataValidation[]): Promise<ISchema> {
        const schemaRes: IMongoSchemaRes = await SitesApiService.getSchemaOfTable(instance, databaseName, collectionName, adminUser.apiPath);
        return await SitesApiService.saveOrUpdateSchema(adminUser, instance, databaseName, collectionName, schemaRes, overrides, validations);
    }

    initTestGlobals(sheetSettings: ISheetSettings, tab: ISheetTab, test: ISheetTestRow, testGlobals: ITestGlobals) {
        const ins: any = tab.tabSettings.ins || sheetSettings.ins;
        const db: any = tab.tabSettings.db || sheetSettings.db;
        let col: any = test.Collection || tab.tabSettings.col || sheetSettings.col;
        const method: any = test.Method || tab.tabSettings.method || sheetSettings.method;
        if (ins === ST.instanceNames.postgresql) col = `${S.ML.m.PostgreSqlUtils.defaultTableSchema}.${col}`; // add default table schema before table.

        testGlobals.urlBase = this.getInstanceApiUrl(ins, db, col);
        testGlobals.token = ST.g.token;
        testGlobals.method = method;
    }

    getInstanceApiUrl(ins: string, db: string, col: string) {
        return `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SCHEMA}/${ST.g.adminUser.apiPath}/${ins}/${db}/${col}`;
    }

    getUrlFromUrlProperty(url: string) {
        return `http://127.0.0.1:${S.am.port}${EApiPaths.API}${url}`;
    }

    // this function is used in excel sheets.
    getUrlForCustomAPI(url: string) {
        return `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.CUSTOM_API}/${ST.g.adminUser.apiPath}${url}`;
    }

    // this function is used in excel sheets.
    async setNewToken() {
        ST.g.token = await ST.ML.m.SitesApiService.getToken(ST.g.apiUser);
    }

    public getAllTabDataTs(sheetInfos: ISheetFormat[]): ISheetFormat[] {
        const sheets: ISheetFormat[] = JSON.parse(JSON.stringify(sheetInfos));
        for (const sheet of sheets) {
            const raw = require(require('path').resolve(__dirname, '../../', sheet.path)).default; // sheet modules are `export default data`.
            sheet.tabs = (raw.tabs || []).map((t: any) => ({
                id: t.id,
                tabSettings: t.tabSettings || {},
                dataRows: t.tests || [],
            }));
            // Inject a synthetic SETTINGS tab so getTabSettings() in RunAllSheets works
            if (raw.settings && Object.keys(raw.settings).length) {
                sheet.tabs.unshift({
                    id: 'SETTINGS',
                    tabSettings: raw.settings,
                    dataRows: [],
                });
            }
        }
        return sheets;
    }

    public async getAllTabDataExcel(sheetInfos: ISheetFormat[]): Promise<ISheetFormat[]> {
        const XLSX = require('xlsx');
        const JSON5 = require('json5');

        const sheets: ISheetFormat[] = JSON.parse(JSON.stringify(sheetInfos));
        for (const sheet of sheets) {
            const excelBuffer = await fs.promises.readFile(sheet.path);
            const workbook = XLSX.read(excelBuffer, { type: 'buffer' });
            sheet.tabs = [];
            for (const sheetName of workbook.SheetNames) {
                const jsonData = XLSX.utils.sheet_to_json(workbook.Sheets[sheetName], {});
                const row1: ISheetTestRow = <any>jsonData[0];
                sheet.tabs.push({
                    tabSettings: <any>JSON5.parse(row1?.Settings || row1?.TestName || '{}'),
                    dataRows: <any>jsonData.splice(1) || [],
                    id: sheetName,
                });
            }
        }
        return sheets;
    }

    async removeAllGitBranches() {
        const adminApiPath = ST.g.adminUserJohn.apiPath;
        const allAvailableBranches = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/git/${adminApiPath}/get-git-branch-list`, undefined, undefined, undefined, { takeFresh: true }, undefined, undefined, false, false);
        for (const br of allAvailableBranches) {
            if (!(br.name === 'master')) {
                const res = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/git/${adminApiPath}/delete-branch`, undefined, undefined, undefined, { name: br.name }, undefined, undefined, false, false);
                if (!res) {
                    S.logger.error(`❌ Remove branch '${br.name}'`);
                    process.exit(1);
                } else S.logger.log(`✔️ Remove branch '${br.name}'`);
            }
        }
    }

    public async commonSitesApiServiceCall(method: ERequestMethod, fullUrl: string, headers, validationType: EValidationDataType, validateData, body, queryParams, timeout: number, getOriginalUndiciResp: boolean, iterateArrayInValidation: boolean): Promise<any> {
        let resp: IAPIResponse<any> = null;
        try {
            const headersTemp = S.ML.m.UndiciUtils.getHeadersForUndici(undefined, headers);
            headersTemp[EHeader.AUTHORIZATION] = ST.accessToken;
            resp = await S.ML.m.UndiciUtils.hitCommonUndiciApi(<any>method, fullUrl, headersTemp, validationType, validateData, body, queryParams, timeout, getOriginalUndiciResp, iterateArrayInValidation);
            return resp.data;
        } catch (e) {
            S.logger.log('Response : ', resp);
            S.logger.error(e);
            throw e;
        }
    }
}

const temp = new TestUtils();
export default temp;
