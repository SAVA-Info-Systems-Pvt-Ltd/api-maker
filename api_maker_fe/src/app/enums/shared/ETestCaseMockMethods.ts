import { EAPIId } from './EAPIId';

/**
 * Every call of `g.sys` a test case can mock, with the name it has in code. One list for the browser (the mock
 * dialog), the sandbox (mocks written in the test code name the method either way : `SCHEMA_GET_ALL` or
 * `g.sys.db.getAll`) and the documentation.
 */
export interface ITestCaseMockMethod {
    /** The id of its API. A call which only code makes (a lock, a limit code counts itself) has a name of its own. */
    id: EAPIId | string;
    name: string;
}

export const TEST_CASE_MOCK_METHODS: ITestCaseMockMethod[] = [
    {
        id: EAPIId.SCHEMA_GET_ALL,
        name: 'g.sys.db.getAll',
    },
    {
        id: EAPIId.SCHEMA_GET_ALL_STREAM,
        name: 'g.sys.db.getAllByStream',
    },
    {
        id: EAPIId.SCHEMA_POST_QUERY,
        name: 'g.sys.db.query',
    },
    {
        id: EAPIId.SCHEMA_POST_QUERY_STREAM,
        name: 'g.sys.db.queryByStream',
    },
    {
        id: EAPIId.SCHEMA_GET_BY_ID,
        name: 'g.sys.db.getById',
    },
    {
        id: EAPIId.SCHEMA_POST_BULK_INSERT,
        name: 'g.sys.db.saveSingleOrMultiple',
    },
    {
        id: EAPIId.SCHEMA_MASTER_SAVE,
        name: 'g.sys.db.masterSave',
    },
    {
        id: EAPIId.SCHEMA_ARRAY_OPERATIONS,
        name: 'g.sys.db.arrayOperations',
    },
    {
        id: EAPIId.SCHEMA_PUT_UPDATE_BY_ID,
        name: 'g.sys.db.updateById',
    },
    {
        id: EAPIId.SCHEMA_UPDATE_MANY,
        name: 'g.sys.db.updateMany',
    },
    {
        id: EAPIId.SCHEMA_PUT_REPLACE_BY_ID,
        name: 'g.sys.db.replaceById',
    },
    {
        id: EAPIId.SCHEMA_DEL_DELETE_BY_ID,
        name: 'g.sys.db.removeById',
    },
    {
        id: EAPIId.SCHEMA_POST_QUERY_DELETE,
        name: 'g.sys.db.removeByQuery',
    },
    {
        id: EAPIId.SCHEMA_POST_AGGREGATE,
        name: 'g.sys.db.aggregate',
    },
    {
        id: EAPIId.SCHEMA_POST_COUNT,
        name: 'g.sys.db.count',
    },
    {
        id: EAPIId.SCHEMA_GET_DISTINCT,
        name: 'g.sys.db.distinct',
    },
    {
        id: EAPIId.SCHEMA_POST_DISTINCT_QUERY,
        name: 'g.sys.db.distinctQuery',
    },

    {
        id: EAPIId.GEN_GET_ALL,
        name: 'g.sys.db.gen.getAllGen',
    },
    {
        id: EAPIId.GEN_GET_ALL_STREAM,
        name: 'g.sys.db.gen.getAllByStreamGen',
    },
    {
        id: EAPIId.GEN_POST_QUERY,
        name: 'g.sys.db.gen.queryGen',
    },
    {
        id: EAPIId.GEN_POST_QUERY_STREAM,
        name: 'g.sys.db.gen.queryByStreamGen',
    },
    {
        id: EAPIId.GEN_GET_BY_ID,
        name: 'g.sys.db.gen.getByIdGen',
    },
    {
        id: EAPIId.GEN_POST_BULK_INSERT,
        name: 'g.sys.db.gen.saveSingleOrMultipleGen',
    },
    {
        id: EAPIId.GEN_MASTER_SAVE,
        name: 'g.sys.db.gen.masterSaveGen',
    },
    {
        id: EAPIId.GEN_ARRAY_OPERATIONS,
        name: 'g.sys.db.gen.arrayOperationsGen',
    },
    {
        id: EAPIId.GEN_PUT_UPDATE_BY_ID,
        name: 'g.sys.db.gen.updateByIdGen',
    },
    {
        id: EAPIId.GEN_UPDATE_MANY,
        name: 'g.sys.db.gen.updateManyGen',
    },
    {
        id: EAPIId.GEN_PUT_REPLACE_BY_ID,
        name: 'g.sys.db.gen.replaceByIdGen',
    },
    {
        id: EAPIId.GEN_DEL_DELETE_BY_ID,
        name: 'g.sys.db.gen.removeByIdGen',
    },
    {
        id: EAPIId.GEN_POST_QUERY_DELETE,
        name: 'g.sys.db.gen.removeByQueryGen',
    },
    {
        id: EAPIId.GEN_POST_AGGREGATE,
        name: 'g.sys.db.gen.aggregateGen',
    },
    {
        id: EAPIId.GEN_POST_COUNT,
        name: 'g.sys.db.gen.countGen',
    },
    {
        id: EAPIId.GEN_GET_DISTINCT,
        name: 'g.sys.db.gen.distinctGen',
    },
    {
        id: EAPIId.GEN_POST_DISTINCT_QUERY,
        name: 'g.sys.db.gen.distinctQueryGen',
    },

    {
        id: EAPIId.ENCRYPT_DATA,
        name: 'g.sys.system.encrypt',
    },
    {
        id: EAPIId.DECRYPT_DATA,
        name: 'g.sys.system.decrypt',
    },
    {
        id: EAPIId.HASH_DATA,
        name: 'g.sys.system.hash',
    },
    {
        id: EAPIId.GET_SECRET,
        name: 'g.sys.system.getSecret',
    },
    {
        id: EAPIId.CALL_EXTERNAL_API,
        name: 'g.sys.system.callExternalApi',
    },
    {
        id: EAPIId.GET_TOKEN,
        name: 'g.sys.system.getToken',
    },
    {
        id: EAPIId.EXECUTE_PLAIN_QUERY,
        name: 'g.sys.system.executeQuery',
    },
    {
        id: EAPIId.GET_TABLE_META,
        name: 'g.sys.system.getTableMeta',
    },
    {
        id: EAPIId.CREATE_INDEXES,
        name: 'g.sys.system.createIndexes',
    },
    {
        id: EAPIId.DROP_INDEXES,
        name: 'g.sys.system.dropIndexes',
    },
    {
        id: EAPIId.GET_INDEXES,
        name: 'g.sys.system.getIndexes',
    },
    {
        id: 'APPLY_RECORDED_CHANGES',
        name: 'g.sys.system.applyRecordedChanges',
    },
    {
        id: 'GET_LOCK',
        name: 'g.sys.system.getLock',
    },
    {
        id: 'RELEASE_LOCK',
        name: 'g.sys.system.releaseLock',
    },
    {
        id: 'VERIFY_SIGNATURE',
        name: 'g.sys.system.verifySignature',
    },
    {
        id: EAPIId.EMIT_EVENT,
        name: 'g.sys.system.emitEvent',
    },
    {
        id: EAPIId.EMIT_EVENT_WS,
        name: 'g.sys.system.emitEventWS',
    },
    {
        id: EAPIId.IS_VALID_DATA_FOR_TABLE,
        name: 'g.sys.system.isValidDataForTable',
    },
    {
        id: EAPIId.IS_VALID_DATA_FOR_CUSTOM_API,
        name: 'g.sys.system.isValidDataForCustomAPI',
    },
    {
        id: EAPIId.IS_VALID_CONNECTION_STRING,
        name: 'g.sys.system.isValidConnectionString',
    },

    {
        id: EAPIId.GET_REDIS_KEY,
        name: 'g.sys.cache.getKey',
    },
    {
        id: EAPIId.SET_REDIS_KEY,
        name: 'g.sys.cache.setKey',
    },
    {
        id: EAPIId.REMOVE_REDIS_KEY,
        name: 'g.sys.cache.removeKey',
    },
    {
        id: EAPIId.RESET_REDIS_CACHE_DB,
        name: 'g.sys.cache.resetCacheDB',
    },
    {
        id: EAPIId.RESET_REDIS_CACHE_CUSTOM_APIS,
        name: 'g.sys.cache.resetCacheCustomApis',
    },
    {
        id: EAPIId.RESET_REDIS_CACHE_SYSTEM_APIS,
        name: 'g.sys.cache.resetCacheSystemApis',
    },
];
