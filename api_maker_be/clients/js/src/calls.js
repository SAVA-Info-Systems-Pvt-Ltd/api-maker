// Written by clients/g_library.py from crates/am-sandbox/assets/javascript/runner.js : change that file, then run `python3 clients/g_library.py`.
// The calls of g.sys, by part : the ones the runner of JavaScript of the engine gives the code of an account.
export const DB_METHODS = Object.freeze(["getAll", "query", "getById", "saveSingleOrMultiple", "masterSave", "arrayOperations", "updateById", "updateMany", "replaceById", "removeById", "removeByQuery", "aggregate", "count", "distinct", "distinctQuery"])
export const STREAM_METHODS = Object.freeze(["getAllByStream", "queryByStream"])
export const SYSTEM_METHODS = Object.freeze(["encrypt", "decrypt", "hash", "getSecret", "callExternalApi", "getToken", "executeQuery", "getTableMeta", "createIndexes", "dropIndexes", "getIndexes", "applyRecordedChanges", "getLock", "releaseLock", "verifySignature", "emitEvent", "emitEventWS", "isValidDataForTable", "isValidDataForCustomAPI", "isValidConnectionString"])
export const CACHE_METHODS = Object.freeze(["getKey", "setKey", "removeKey", "resetCacheDB", "resetCacheCustomApis", "resetCacheSystemApis"])
