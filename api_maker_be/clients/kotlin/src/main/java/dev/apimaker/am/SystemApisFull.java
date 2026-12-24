// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/** g.sys.system.full : the calls of g.sys.system, each with its whole answer. */
public final class SystemApisFull {
    private final Run run;

    SystemApisFull(Run run) {
        this.run = run;
    }

    /**
     * Encrypts any value (serialized first, so decrypt gives the same type back) with {@code
     * common.encryptionAlgorithmFETransfer} and {@code common.secretFETransfer} of your secret (the keys
     * an app can decrypt with), or with the {@code algorithm} and {@code pass} given. Returns the
     * encrypted text.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<String> encrypt(Object data) {
        return new ApiResponse<>(run.full("system.encrypt", data), Read::text);
    }

    /**
     * encrypt with the algorithm and the key given, in place of the ones of your secret : {@code AES},
     * {@code RC4} or {@code TRIPLEDES}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<String> encryptWith(Object data, String algorithm) {
        return new ApiResponse<>(run.full("system.encrypt", data, algorithm), Read::text);
    }

    /**
     * encrypt with the algorithm and the key given, in place of the ones of your secret : {@code AES},
     * {@code RC4} or {@code TRIPLEDES}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<String> encryptWith(Object data, String algorithm, String pass) {
        return new ApiResponse<>(run.full("system.encrypt", data, algorithm, pass), Read::text);
    }

    /**
     * Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type
     * (an object for an object). {@code null} when the text does not decrypt with the key.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> decrypt(String data) {
        return new ApiResponse<>(run.full("system.decrypt", data), Read::any);
    }

    /**
     * decrypt with the algorithm and the key given, in place of the ones of your secret.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> decryptWith(String data, String algorithm) {
        return new ApiResponse<>(run.full("system.decrypt", data, algorithm), Read::any);
    }

    /**
     * decrypt with the algorithm and the key given, in place of the ones of your secret.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> decryptWith(String data, String algorithm, String pass) {
        return new ApiResponse<>(run.full("system.decrypt", data, algorithm, pass), Read::any);
    }

    /**
     * Hashes any value (SHA256, with {@code common.nonce} of your secret, else {@code common.secret}) :
     * the same value always gives the same hex string, the one a field with {@code conversions: {
     * hashing: true }} stores. Compare hashes, not values.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<String> hash(Object data) {
        return new ApiResponse<>(run.full("system.hash", data), Read::text);
    }

    /**
     * Reads your secret : {@code name} is a path with dots ('stripe.apiKey',
     * 'common.connectionString.mysql_8'), a path to an object gives the object, and an array of paths
     * gives an array of values. {@code fromSecretName} reads another secret of your account than the
     * default one. A name your default secret has no value for is read from the environment : the
     * variables the server lists in {@code am__secretsFromEnvironment}, and for a project moved from
     * Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> getSecret(String name) {
        return new ApiResponse<>(run.full("system.getSecret", name), Read::any);
    }

    /**
     * Reads your secret : {@code name} is a path with dots ('stripe.apiKey',
     * 'common.connectionString.mysql_8'), a path to an object gives the object, and an array of paths
     * gives an array of values. {@code fromSecretName} reads another secret of your account than the
     * default one. A name your default secret has no value for is read from the environment : the
     * variables the server lists in {@code am__secretsFromEnvironment}, and for a project moved from
     * Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> getSecret(String name, String fromSecretName) {
        return new ApiResponse<>(run.full("system.getSecret", name, fromSecretName), Read::any);
    }

    /**
     * getSecret for several paths : their values, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Object>> getSecrets(List<String> names) {
        return new ApiResponse<>(run.full("system.getSecret", names), Read::values);
    }

    /**
     * getSecret for several paths : their values, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Object>> getSecrets(List<String> names, String fromSecretName) {
        return new ApiResponse<>(run.full("system.getSecret", names, fromSecretName), Read::values);
    }

    /**
     * Calls an HTTP API from the server : {@code { url, method, headers, queryParams, body, timeout }}.
     * Returns its answer {@code { statusCode, ok, headers, body }}, the body parsed when it is JSON.
     * {@code bodyType} sends a form, files or bytes, {@code auth} says who asks, {@code responseType} and
     * {@code download} say how the answer is given, {@code followRedirects}, {@code retry}, {@code
     * throwOnError} and {@code allowFailure} what happens on the way.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<ExternalApiResponse> callExternalApi(CallExternalApi data) {
        return new ApiResponse<>(run.full("system.callExternalApi", data), ExternalApiResponse::of);
    }

    /**
     * Several calls : a list runs them one after the other, {@code { type: 'parallel', data: [...] }} at
     * once, and groups nest. {@code id} names a call, {@code preProcess} and {@code postProcess} copy
     * values between calls. Gives a list of answers, nested like the calls.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Object>> callExternalApis(Object data) {
        return new ApiResponse<>(run.full("system.callExternalApi", data), Read::values);
    }

    /**
     * A token : of an API user ({@code { u, p }}, without name), of a person with the {@code name} of a
     * DB token generator ({@code { name, u, p }}), or a new one from a {@code refresh_token}. Returns
     * {@code { token, refresh_token, expires_in }}.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<TokenResponse> getToken(GetToken data) {
        return new ApiResponse<>(run.full("system.getToken", data), TokenResponse::of);
    }

    /**
     * Several tokens in one call : the answers in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<TokenResponse>> getTokens(List<GetToken> data) {
        return new ApiResponse<>(run.full("system.getToken", data), item -> Read.list(item, TokenResponse::of));
    }

    /**
     * Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB
     * ({@code { dbStats: 1 }}). Returns what the driver returns, the rows for a SELECT. {@code database}
     * : required on MongoDB and PostgreSQL.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Object> executeQuery(ExecuteQuery query) {
        return new ApiResponse<>(run.full("system.executeQuery", query), Read::any);
    }

    /**
     * The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
     * documents. Handy in a migration which adds a column once.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<TableMetaField>> getTableMeta(GetTableMeta data) {
        return new ApiResponse<>(run.full("system.getTableMeta", data), item -> Read.list(item, TableMetaField::of));
    }

    /**
     * getTableMeta for several tables : one list of columns per table, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<TableMetaField>>> getTableMetas(List<GetTableMeta> data) {
        return new ApiResponse<>(run.full("system.getTableMeta", data), item -> Read.list(item, inner -> Read.list(inner, TableMetaField::of)));
    }

    /**
     * Creates indexes on your tables and collections, on any of your databases, in one call. With
     * ifNotExists (the default) an index that is there already, by name or by the same fields, is
     * reported as EXISTS and left alone, so the call can run again and again : a migration script can
     * rely on it.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<IndexOperationResult>> createIndexes(CreateIndexes data) {
        return new ApiResponse<>(run.full("system.createIndexes", data), item -> Read.list(item, IndexOperationResult::of));
    }

    /**
     * Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as
     * an error.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<IndexOperationResult>> dropIndexes(DropIndexes data) {
        return new ApiResponse<>(run.full("system.dropIndexes", data), item -> Read.list(item, IndexOperationResult::of));
    }

    /**
     * dropIndexes for several tables in one call.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<IndexOperationResult>> dropIndexesOfMany(List<DropIndexes> data) {
        return new ApiResponse<>(run.full("system.dropIndexes", data), item -> Read.list(item, IndexOperationResult::of));
    }

    /**
     * The indexes of a table or collection : name, fields with their order, unique.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<IndexInfo>> getIndexes(GetIndexes data) {
        return new ApiResponse<>(run.full("system.getIndexes", data), item -> Read.list(item, IndexInfo::of));
    }

    /**
     * The indexes of several tables : one list per table, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<IndexInfo>>> getIndexesOfMany(List<GetIndexes> data) {
        return new ApiResponse<>(run.full("system.getIndexes", data), item -> Read.list(item, inner -> Read.list(inner, IndexInfo::of)));
    }

    /**
     * Makes the changes the panel recorded into a migration script, in order, and is safe to run again
     * and again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it
     * made before and is missing (a table removed by hand) is made again (APPLIED), the rest runs once
     * per server. The first which fails throws. Any code can call it : a migration script, a custom API,
     * a scheduler, code sent from the API Testing page.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<RecordedChangeResult>> applyRecordedChanges(ApplyRecordedChanges data) {
        return new ApiResponse<>(run.full("system.applyRecordedChanges", data), item -> Read.list(item, RecordedChangeResult::of));
    }

    /**
     * Takes a lock shared by every run of your code, on every server and in every runner : one run at a
     * time does what it guards (or {@code maxHolders} runs). Give a name, or {@code { name, ttlSeconds,
     * waitSeconds, tries, retryDelayMs, maxHolders }}. While others hold it the answer is {@code
     * acquired: false} at once, unless the call waits for it. The lock frees itself after ttlSeconds (60
     * by default) : a run which crashes never blocks the others. Code only : no system API answers it
     * over HTTP.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Lock> getLock(GetLock data) {
        return new ApiResponse<>(run.full("system.getLock", data), Lock::of);
    }

    /**
     * Releases a lock getLock gave you : a run which waits for it gets it at once. {@code true} when your
     * code held it until now, {@code false} when its hold had ended (its ttlSeconds were over : others
     * may have held it meanwhile). Give the lock, or its token ; a lock which was not taken releases
     * nothing ({@code false}). Code only, as getLock.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Boolean> releaseLock(String token) {
        return new ApiResponse<>(run.full("system.releaseLock", token), Read::flag);
    }

    /**
     * Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe,
     * GitHub, Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody
     * finds the right one by its time. {@code true} or {@code false}, never an error for a wrong
     * signature. Without {@code payload} the {@code signature} is compared with the secret itself : a
     * shared key. Code only : no system API answers it over HTTP.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Boolean> verifySignature(VerifySignature data) {
        return new ApiResponse<>(run.full("system.verifySignature", data), Read::flag);
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<EmittedEvent> emitEvent(String eventName) {
        return new ApiResponse<>(run.full("system.emitEvent", eventName), EmittedEvent::of);
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<EmittedEvent> emitEvent(String eventName, Object eventData) {
        return new ApiResponse<>(run.full("system.emitEvent", eventName, eventData), EmittedEvent::of);
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<EmittedEvent> emitEvent(String eventName, Object eventData, List<String> executeListeners) {
        return new ApiResponse<>(run.full("system.emitEvent", eventName, eventData, executeListeners), EmittedEvent::of);
    }

    /**
     * Sends {@code eventData} to the clients subscribed to this WebSocket event of your account. Returns
     * how many subscriptions it reached.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> emitEventWS(String eventName) {
        return new ApiResponse<>(run.full("system.emitEventWS", eventName), Read::whole);
    }

    /**
     * Sends {@code eventData} to the clients subscribed to this WebSocket event of your account. Returns
     * how many subscriptions it reached.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Long> emitEventWS(String eventName, Object eventData) {
        return new ApiResponse<>(run.full("system.emitEventWS", eventName, eventData), Read::whole);
    }

    /**
     * Runs the schema of a table on {@code data} without writing anything : the errors a save would give
     * ({@code sendingTo: 'UPDATE'} : an update by id, only the fields present are checked). {@code []}
     * when the data is fine ; an array of data gives one list per object.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<ResponseError>> isValidDataForTable(IsValidDataForTable data) {
        return new ApiResponse<>(run.full("system.isValidDataForTable", data), item -> Read.list(item, ResponseError::of));
    }

    /**
     * Several checks : one list of errors per item, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<ResponseError>>> isValidDataForTables(List<IsValidDataForTable> data) {
        return new ApiResponse<>(run.full("system.isValidDataForTable", data), item -> Read.list(item, inner -> Read.list(inner, ResponseError::of)));
    }

    /**
     * Checks {@code data} against the body ({@code type: 'BODY'}) or query params ({@code
     * 'QUERY_PARAMS'}) schema of a custom API, without calling it. {@code []} when fine.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<ResponseError>> isValidDataForCustomAPI(IsValidDataForCustomAPI data) {
        return new ApiResponse<>(run.full("system.isValidDataForCustomAPI", data), item -> Read.list(item, ResponseError::of));
    }

    /**
     * Several checks : one list of errors per item, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<List<ResponseError>>> isValidDataForCustomAPIs(List<IsValidDataForCustomAPI> data) {
        return new ApiResponse<>(run.full("system.isValidDataForCustomAPI", data), item -> Read.list(item, inner -> Read.list(inner, ResponseError::of)));
    }

    /**
     * Opens a connection with this connection string and closes it : {@code { success: true, data: true
     * }} when the database answers, else {@code { success: false, data: false, error }}. An array gives
     * an array.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<Checked> isValidConnectionString(IsValidConnectionString data) {
        return new ApiResponse<>(run.full("system.isValidConnectionString", data), Checked::of);
    }

    /**
     * isValidConnectionString for several connection strings : one answer per item, in the same order.
     *
     * <p>Gives the whole answer : {@code success}, {@code statusCode}, {@code data}, {@code errors}… The
     * errors of the API are in it, they are not thrown.
     */
    public ApiResponse<List<Checked>> isValidConnectionStrings(List<IsValidConnectionString> data) {
        return new ApiResponse<>(run.full("system.isValidConnectionString", data), item -> Read.list(item, Checked::of));
    }
}
