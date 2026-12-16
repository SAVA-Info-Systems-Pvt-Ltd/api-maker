import ML from '../ModuleLoader';
import S from '../Settings';
import ST from '../SettingsTest';
import { EApiPaths, ERequestMethod } from '../src/assets/schema-types/types';
import TML from './TestModuleLoader';
import { EBackendType } from '../src/app/enums/shared/EBackendType';

export const mochaHooks = async () => {
    await startAppFully();
    return {
        async beforeAll() {
            const DH = require('../src/startup/DH').default;
            DH.global.BE_TYPE = EBackendType.AM;
            try {
                ST.g.adminUser = S.resolveJson5(ST.json.test_admin_user);
                ST.g.adminUserJohn = S.resolveJson5(ST.json.test_admin_user_john);
                await cleanUserAndRedis();
                ST.g.adminUser = ST.g.adminUserJohn = undefined;

                ST.g.adminUser = await ST.ML.m.TestUtils.createTestAdminUser();
                ST.g.adminUserJohn = await ST.ML.m.TestUtils.createTestAdminUser(ST.json.test_admin_user_john);
                await ST.ML.m.TestUtils.createTestSecret(ST.g.adminUserJohn);
                await cleanTestingRelatedRedisCache();
                ST.g.apiSecret = await ST.ML.m.TestUtils.createTestSecret(ST.g.adminUser);
                ST.g.apiSecretOne = await ST.ML.m.TestUtils.createTestSecretOne(ST.g.adminUser);
                ST.g.apiSecretTwo = await ST.ML.m.TestUtils.createTestSecretTwo(ST.g.adminUser);
                await ST.ML.m.TestUtils.loadAllInstances(ST.g.adminUser, ST.g.apiSecret);

                const output: PromiseFulfilledResult<any>[] = <any>await Promise.allSettled([
                    ST.ML.m.TestUtils.createTestGroupFullPermission(),
                    ST.ML.m.TestUtils.createTestGroupFullPermission2(),
                    ST.ML.m.TestUtils.createTestGroupPartialPermission(),
                    ST.ML.m.TestUtils.createTestGroupNotPermission(),
                    ST.ML.m.TestUtils.removeAllGitBranches(),
                    ST.ML.m.TestUtils.createGitDevAccounts(),
                    ST.ML.m.TestUtils.createDbTokenGenerators(ST.g.adminUser),
                ]);

                ST.g.group = output[0].value;
                ST.g.group2 = output[1].value;
                ST.g.group3 = output[2].value;
                ST.g.group4 = output[3].value;

                ST.g.apiUser = await ST.ML.m.TestUtils.createTestApiUser(ST.g.adminUser, ST.g.group, ST.g.group2, ST.g.group3);
                ST.g.apiUser.password = 'testApiUser';
                ST.g.token = await ST.ML.m.SitesApiService.getToken(ST.g.apiUser);
                await Promise.allSettled([
                    ST.ML.m.TestUtils.setAllDatabases.bind(ST.ML.m.TestUtils)(),
                ]);
            } catch (e) {
                await cleanUserAndRedis();
                S.logger.error(e);
                process.exit(1);
            }
            // Delete temporary created database and collection for test
            try {
                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.DELETE, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/${ST.g.instances.mongodb.name}/abcd/collections/abcd`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/remove-database`, undefined, undefined, undefined, {
                    database: 'abcd',
                    instanceName: ST.g.instances.mongodb.name,
                }, undefined, undefined, false, true);

                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.DELETE, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/${ST.g.instances.mongodb.name}/date_comparison/collections/date_comparison`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/remove-database`, undefined, undefined, undefined, {
                    database: 'date_comparison',
                    instanceName: ST.g.instances.mongodb.name,
                }, undefined, undefined, false, true);

                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.DELETE, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/${ST.g.instances.mongodb.name}/newJohnDb/collections/newJohnCol`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/remove-database`, undefined, undefined, undefined, {
                    database: 'newJohnDb',
                    instanceName: ST.g.instances.mongodb.name,
                }, undefined, undefined, false, true);

                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.DELETE, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/${ST.g.instances.mongodb.name}/newDannyDb/collections/newDannyCol`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
                await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SITES}/instances/${ST.g.adminUser.apiPath}/remove-database`, undefined, undefined, undefined, {
                    database: 'newDannyDb',
                    instanceName: ST.g.instances.mongodb.name,
                }, undefined, undefined, false, true);
            } catch (e) {
                console.log(e);
            }
        },
        async afterAll() {
            await cleanUserAndRedis();
            await ST.ML.m.TestUtils.cleanAllDatabases.bind(ST.ML.m.TestUtils)();
            setTimeout(() => {
                process.exit(0);
            });
        },
        beforeEach() { // before each test case.
        },
        afterEach() {
        },
    };
};

async function startAppFully() {
    S.setAm(S.resolveJson('package.json')); // load settings from package.json
    await Promise.allSettled([
        ML.loadAll(), // Load all modules
        TML.loadAll(),
    ]);

    S.ML.m.RedisUtils.load();
    await S.ML.m.DockerUtils.createDockerInstanceIfNotCreated();
    return;
}

async function cleanUserAndRedis() {
    await Promise.allSettled([
        ST.ML.m.SitesApiService.deleteById('users', ST.g.adminUser._id), // it will cleanup all the saved documents associated with that user.
        ST.ML.m.SitesApiService.deleteById('users', ST.g.adminUserJohn._id), // it will cleanup all the saved documents associated with that user.
        cleanTestingRelatedRedisCache(),
    ]);
}

async function cleanTestingRelatedRedisCache() {
    await Promise.allSettled([
        S.ML.m.RedisUtils.removeAllInternalRedisKeys(S.ML.m.DH.redisInternal, ST.g.adminUser),
        S.ML.m.RedisUtils.removeAllExternalRedisKeys(S.ML.m.DH.redisExternal, ST.g.adminUser),
        S.ML.m.RedisUtils.removeAllInternalRedisKeys(S.ML.m.DH.redisInternal, ST.g.adminUserJohn),
        S.ML.m.RedisUtils.removeAllExternalRedisKeys(S.ML.m.DH.redisExternal, ST.g.adminUserJohn),
        S.ML.m.RedisUtils.removeAllInternalRedisKeys(S.ML.m.DH.redisInternal, ST.g.devAccountDanny),
        S.ML.m.RedisUtils.removeAllExternalRedisKeys(S.ML.m.DH.redisExternal, ST.g.devAccountDanny),
    ]);
}
