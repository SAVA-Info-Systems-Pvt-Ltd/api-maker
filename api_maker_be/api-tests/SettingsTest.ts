import { IUser } from './src/app/interfaces/shared/models/IUser';
import { IApiUser } from './src/app/interfaces/shared/models/IApiUser';
import { IGroup } from './src/app/interfaces/shared/models/IGroup';
import { IInstance } from './src/app/interfaces/shared/models/IInstance';
import type * as mongoose from 'mongoose'; // Types only : the package is not loaded at runtime.
import { Connection } from 'mongoose';
import { ISheetFormat } from './test/interfaces/ISheetFormat';
import TestModuleLoader from './test/TestModuleLoader';
import DATABASES, { withDatabase } from './test/Utils/Databases';
import { ISecret } from './src/app/interfaces/shared/models/ISecret';

class SettingsTest {
    public isLoaded: boolean = true;
    public accessToken = 'abcd_6666666666'; // start BE with this token by passing as environment variable ACCESS_TOKEN. If it's value is present in it, it will skip jwt validation of it.

    ML: typeof TestModuleLoader;
    SETTINGS = 'SETTINGS';

    setML(ML: any) {
        this.ML = ML;
    }

    json = {
        test_admin_user: 'test/data/json/test_admin_user.json5',
        test_admin_user_john: 'test/data/json/test_admin_user_john.json5',
        test_api_user: 'test/data/json/test_api_user.json5',
        test_api_secret: 'test/data/json/test_api_secret.json5',
        test_group: 'test/data/json/test_group.json5',
        test_instances: 'test/data/json/test_instances.json5',
        test_custom_api_sleepTime: 'test/data/json/test_custom_api_sleepTime.json5',
        test_git_dev_users: 'test/data/json/test_git_dev_users.json5',
        test_db_token_generators: 'test/data/json/test_db_token_generators.json5',
    };

    /** The MongoDB the models of the sheets write to directly : the one of the instance mongodb, its database inventory. */
    mongooseModelConnectionString = withDatabase(DATABASES.mongodb, 'inventory');

    /** Set false instance name for which we don't want to run test cases. */
    runTestCaseFor = {
        mongodb: true,
        mysql_8: true,
        mariadb: true,
        postgresql: true,
    };

    instanceNames = {
        mongodb: 'mongodb',
        mysql_8: 'mysql_8',
        dev_mysql_8: 'dev_mysql_8',
        mariadb: 'mariadb',
        postgresql: 'postgresql',
    };

    databases = {
        inventory: 'inventory',
        INVENTORY: 'INVENTORY',
    };

    tables = { // all table names should ends with s
        public: { // used in postgresql
            customers: 'public.customers',
            customers_strs: 'public.customers_strs',
            products: 'public.products',
            customer_profile_image_maps: 'public.customer_profile_image_maps',
            orders: 'public.orders',
            arrayOperationsTests: 'public.array_operation_tests',
            cities: 'public.cities',
            states: 'public.states',
            countries: 'public.countries',
            users: 'public.users',
            managers: 'public.managers',
            branches: 'public.branches',
            cps: 'public.cps',
            cscs: 'public.cscs',
            all_types: 'public.all_types',
        },
        customers: 'customers',
        customers_strs: 'customers_strs',
        products: 'products',
        customer_profile_image_maps: 'customer_profile_image_maps',
        orders: 'orders',
        arrayOperationsTests: 'array_operation_tests',
        cities: 'cities',
        states: 'states',
        countries: 'countries',
        customer_products: 'customer_products',
        users: 'users',
        managers: 'managers',
        mobiles: 'mobiles',
        mobile_companies: 'mobile_companies',
        mobile_stores: 'mobile_stores',
        all_types: 'all_types',
        branches: 'branches',
        cps: 'cps',
        cscs: 'cscs',
    };

    g: {
        adminUser: IUser;
        adminUserJohn: IUser;
        apiUser: IApiUser;
        apiSecret: ISecret;
        apiSecretOne: ISecret;
        apiSecretTwo: ISecret;
        group: IGroup;
        group2: IGroup;
        group3: IGroup;
        group4: IGroup;
        token: string;
        instances: {
            mysql_8: IInstance;
            mariadb: IInstance;
            postgresql: IInstance;
            mongodb: IInstance;
        }
        testUserGeneratedInstances: IInstance[]; // use for test cases

        devAccountDanny: IUser;
        devAccountKevin: IUser;
        gitUrlWithCredentials: string;
        secretS3KeysCode;
        sleepTimeCustomApi;

    } = <any>{ instances: {} };

    mongooseConnection: Connection;

    setMongooseConnection(value: any) {
        this.mongooseConnection = value;
    }

    mongooseModels: {
        customers: typeof mongoose.Model
        products: typeof mongoose.Model
        customersStrs: typeof mongoose.Model
        orders: typeof mongoose.Model,
        arrayOperationsTests: typeof mongoose.Model
        cities: typeof mongoose.Model
        states: typeof mongoose.Model
        countries: typeof mongoose.Model
        mobiles: typeof mongoose.Model
        mobileCompanies: typeof mongoose.Model
        mobileStores: typeof mongoose.Model
        users: typeof mongoose.Model
        managers: typeof mongoose.Model,
        branches: typeof mongoose.Model,
        cps: typeof mongoose.Model,
        cscs: typeof mongoose.Model,
        allTypes: typeof mongoose.Model,
    } = <any>{};

    sheetsTs = {
        GET_BY_ID: <ISheetFormat[]>[{
            name: 'GET BY ID',
            path: 'test/data/ts/sheets/1_GET_BY_ID.ts',
        }],
        GET_ALL: <ISheetFormat[]>[{
            name: 'GET ALL',
            path: 'test/data/ts/sheets/2_GET_ALL.ts',
        }],
        BULK_INSERT_POST: <ISheetFormat[]>[{
            name: 'BULK_INSERT_POST',
            path: 'test/data/ts/sheets/3_BULK_INSERT_POST.ts',
        }],
        PUT: <ISheetFormat[]>[{
            name: 'PUT',
            path: 'test/data/ts/sheets/4_PUT.ts',
        }],
        PUT_REPLACE: <ISheetFormat[]>[{
            name: 'PUT_REPLACE',
            path: 'test/data/ts/sheets/5_PUT_REPLACE.ts',
        }],
        DELETE: <ISheetFormat[]>[{
            name: 'DELETE',
            path: 'test/data/ts/sheets/6_DELETE.ts',
        }],
        QUERY: <ISheetFormat[]>[{
            name: 'QUERY',
            path: 'test/data/ts/sheets/7_QUERY.ts',
        }],
        // Every query operator of MongoDB in `find`, on each of the four kinds of database : it only reads.
        FIND_OPERATORS: <ISheetFormat[]>[{
            name: 'FIND_OPERATORS',
            path: 'test/data/ts/sheets/53_FIND_OPERATORS.ts',
        }],
        QUERY_GET_DATA_BY_STREAM: <ISheetFormat[]>[{
            name: 'QUERY_GET_DATA_BY_STREAM',
            path: 'test/data/ts/sheets/39_QUERY_GET_DATA_BY_STREAM.ts',
        }],
        ALL_BY_STREAM: <ISheetFormat[]>[{
            name: 'ALL_BY_STREAM',
            path: 'test/data/ts/sheets/8_ALL_BY_STREAM.ts',
        }],
        AGGREGATE: <ISheetFormat[]>[{
            name: 'AGGREGATE',
            path: 'test/data/ts/sheets/9_AGGREGATE.ts',
        }],
        COUNT: <ISheetFormat[]>[{
            name: 'COUNT',
            path: 'test/data/ts/sheets/10_COUNT.ts',
        }],
        DISTINCT: <ISheetFormat[]>[{
            name: 'DISTINCT',
            path: 'test/data/ts/sheets/11_DISTINCT.ts',
        }],
        DISTINCT_POST: <ISheetFormat[]>[{
            name: 'DISTINCT_POST',
            path: 'test/data/ts/sheets/12_DISTINCT_POST.ts',
        }],
        QUERY_FOR_DELETE_DATA: <ISheetFormat[]>[{
            name: 'QUERY_FOR_DELETE_DATA',
            path: 'test/data/ts/sheets/13_QUERY_FOR_DELETE_DATA.ts',
        }],
        CALL_EXTERNAL_API: <ISheetFormat[]>[{
            name: 'CALL_EXTERNAL_API',
            path: 'test/data/ts/sheets/14_CALL_EXTERNAL_API.ts',
        }],
        ARRAY_OPERATIONS_TEST: <ISheetFormat[]>[{
            name: 'ARRAY_OPERATIONS_TEST',
            path: 'test/data/ts/sheets/15_ARRAY_OPERATIONS_TEST.ts',
        }],
        PUT_UPDATE_MANY: <ISheetFormat[]>[{
            name: 'PUT_UPDATE_MANY',
            path: 'test/data/ts/sheets/16_PUT_UPDATE_MANY.ts',
        }],
        MASTER_SAVE_UPDATE_SINGLE_MULTIPLE: <ISheetFormat[]>[{
            name: 'MASTER_SAVE_UPDATE_SINGLE_MULTIPLE',
            path: 'test/data/ts/sheets/17_MASTER_SAVE_UPDATE_SINGLE_MULTIPLE.ts',
        }],
        GEN_DB_INSTANCE_APIS: <ISheetFormat[]>[{
            name: 'GEN_DB_INSTANCE_APIS',
            path: 'test/data/ts/sheets/18_GEN_DB_INSTANCE_APIS.ts',
        }],
        CUSTOM_APIS: <ISheetFormat[]>[{
            name: 'CUSTOM_APIS',
            path: 'test/data/ts/sheets/19_CUSTOM_APIS.ts',
        }],
        SYSTEM_APIS: <ISheetFormat[]>[{
            name: 'SYSTEM_APIS',
            path: 'test/data/ts/sheets/20_SYSTEM_APIS.ts',
        }],
        UTILITY: <ISheetFormat[]>[{
            name: 'UTILITY',
            path: 'test/data/ts/sheets/22_UTILITY.ts',
        }],
        ALL_EVENTS: <ISheetFormat[]>[{
            name: 'ALL_EVENTS',
            path: 'test/data/ts/sheets/23_ALL_EVENTS.ts',
        }],
        USERS_AND_PERMISSION: <ISheetFormat[]>[{
            name: 'USERS_AND_PERMISSION',
            path: 'test/data/ts/sheets/24_USERS_AND_PERMISSION.ts',
        }],
        LOG_PROFILE_TABLE_AND_MIGRATION: <ISheetFormat[]>[{
            name: 'LOG_PROFILE_TABLE_AND_MIGRATION',
            path: 'test/data/ts/sheets/25_LOG_PROFILE_TABLE_AND_MIGRATION.ts',
        }],
        GEN_DB_IN_CUSTOM_APIS: <ISheetFormat[]>[{
            name: 'GEN_DB_IN_CUSTOM_APIS',
            path: 'test/data/ts/sheets/26_GEN_DB_IN_CUSTOM_APIS.ts',
        }],
        OTHERS: <ISheetFormat[]>[{
            name: 'OTHERS',
            path: 'test/data/ts/sheets/27_OTHERS.ts',
        }],
        VERSION_APIS: <ISheetFormat[]>[{
            name: 'VERSION_APIS',
            path: 'test/data/ts/sheets/29_VERSION_APIS.ts',
        }],
        PRE_HOOK: <ISheetFormat[]>[{
            name: 'PRE_HOOK',
            path: 'test/data/ts/sheets/30_PRE_HOOK.ts',
        }],
        WARNINGS_ERRORS: <ISheetFormat[]>[{
            name: 'WARNINGS_ERRORS',
            path: 'test/data/ts/sheets/31_WARNINGS_ERRORS.ts',
        }],
        LOGGER_LOGS: <ISheetFormat[]>[{
            name: 'LOGGER_LOGS',
            path: 'test/data/ts/sheets/32_LOGGER_LOGS.ts',
        }],
        CUSTOM_API_ALL_DB: <ISheetFormat[]>[{
            name: 'CUSTOM_API_ALL_DB',
            path: 'test/data/ts/sheets/33_CUSTOM_API_ALL_DB.ts',
        }],
        OTHERS_ALL_DB: <ISheetFormat[]>[{
            name: 'OTHERS_ALL_DB',
            path: 'test/data/ts/sheets/34_OTHERS_ALL_DB.ts',
        }],
        WEB_SOCKET_TEST: <ISheetFormat[]>[{
            name: 'WEB_SOCKET_TEST',
            path: 'test/data/ts/sheets/36_WEB_SOCKET_TEST.ts',
        }],
        // Not run : 20 of its 154 rows are about the 'authTokenInfo' settings of before the auth providers, and fail (134 pass).
        // They need rewriting for 'authProviders'.
        AUTHORIZATION_TOKEN: <ISheetFormat[]>[{
            name: 'AUTHORIZATION_TOKEN',
            path: 'test/data/ts/sheets/37_AUTHORIZATION_TOKEN.ts',
        }],
        X_NO_COMPRESSION: <ISheetFormat[]>[{
            name: 'X_NO_COMPRESSION',
            path: 'test/data/ts/sheets/38_X_NO_COMPRESSION.ts',
        }],
        TEST_CASES_FEATURE: <ISheetFormat[]>[{
            name: 'TEST_CASES_FEATURE',
            path: 'test/data/ts/sheets/40_TEST_CASES_FEATURE.ts',
        }],
        TEST_RUNNER: <ISheetFormat[]>[{
            name: 'TEST_RUNNER',
            path: 'test/data/ts/sheets/48_TEST_RUNNER.ts',
        }],
        DB_COL_API_SETTINGS: <ISheetFormat[]>[{
            name: 'DB_COL_API_SETTINGS',
            path: 'test/data/ts/sheets/42_DB_COL_API_SETTINGS.ts',
        }],
        // Starts a server of its own for every kind of database (test/Utils/DbRestartTestUtils.ts), stops and starts them, removes them at its end.
        TIME_TAKING_DB_RESTART: <ISheetFormat[]>[{
            name: 'TIME_TAKING_DB_RESTART',
            path: 'test/data/ts/sheets/35_TIME_TAKING_DB_RESTART.ts',
        }],
        VIRTUAL_FIELD: <ISheetFormat[]>[{
            name: 'VIRTUAL_FIELD',
            path: 'test/data/ts/sheets/44_VIRTUAL_FIELD.ts',
        }],
        API_SECURITY_REPORT: <ISheetFormat[]>[{
            name: 'API_SECURITY_REPORT',
            path: 'test/data/ts/sheets/46_API_SECURITY_REPORT.ts',
        }],
        // Separate sandboxes of custom APIs (a group on Bun shared by two APIs, its sandbox count, x-am-run-in-sandbox,
        // its restart) and the packages of the Sandbox Settings for code on the machine of the server.
        SEPARATE_SANDBOXES: <ISheetFormat[]>[{
            name: 'SEPARATE_SANDBOXES',
            path: 'test/data/ts/sheets/54_SEPARATE_SANDBOXES.ts',
        }],
        // The version column of a table : updates and replaces by id are taken only with the version the row has now.
        CONCURRENCY_CONTROL: <ISheetFormat[]>[{
            name: 'CONCURRENCY_CONTROL',
            path: 'test/data/ts/sheets/51_CONCURRENCY_CONTROL.ts',
        }],
        ADMIN_PAGES: <ISheetFormat[]>[{
            name: 'ADMIN_PAGES',
            path: 'test/data/ts/sheets/52_ADMIN_PAGES.ts',
        }],
        // It pushes to and pulls from a remote of its own, on this machine (test/Utils/GitServerTestUtils.ts), and ends by
        // removing the account John, its developers with it : after the sheets which use them, before TICKET_726 which
        // removes the schema of customers.
        GIT_TESTS: <ISheetFormat[]>[{
            name: 'GIT_TESTS',
            path: 'test/data/ts/sheets/41_GIT_TESTS.ts',
        }],
        // The product tour : what a person keeps of the tour, and the facts of its account. No clean start : this account is shared.
        PRODUCT_TOUR: <ISheetFormat[]>[{
            name: 'PRODUCT_TOUR',
            path: 'test/data/ts/sheets/56_PRODUCT_TOUR.ts',
        }],
        // Schedulers on their interval, on each of the four kinds of database : they leave rows in the countries of each.
        ALL_SCHEDULERS: <ISheetFormat[]>[{
            name: 'ALL_SCHEDULERS',
            path: 'test/data/ts/sheets/21_ALL_SCHEDULERS.ts',
        }],
        // The last one : it removes the schema of the customers of MongoDB, which the other sheets use.
        TICKET_726: <ISheetFormat[]>[{
            name: 'TICKET_726',
            path: 'test/data/ts/sheets/43_TICKET_726.ts',
        }],
    };
}

const temp = new SettingsTest();
export default temp;
