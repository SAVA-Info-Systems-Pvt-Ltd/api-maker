// The calls of a part of g.sys, with their types. Written from types.ts : do not edit.

package dev.apimaker.am;

import java.util.List;

/**
 * g.sys.system : The system APIs : encrypt, decrypt, hash, getToken, getSecret, callExternalApi,
 * executeQuery, getTableMeta, createIndexes, getIndexes, emitEvent, emitEventWS, data validations...
 */
public final class SystemApis {
    private final Run run;

    /**
     * The same calls, each with its whole answer : {@code success}, {@code statusCode}, {@code data},
     * {@code errors}, {@code totalCount}… The errors of the API are in the answer, they are not thrown.
     */
    public final SystemApisFull full;

    SystemApis(Run run) {
        this.run = run;
        this.full = new SystemApisFull(run);
    }

    /**
     * Encrypts any value (serialized first, so decrypt gives the same type back) with {@code
     * common.encryptionAlgorithmFETransfer} and {@code common.secretFETransfer} of your secret (the keys
     * an app can decrypt with), or with the {@code algorithm} and {@code pass} given. Returns the
     * encrypted text.
     */
    public String encrypt(Object data) {
        return Read.text(run.call("system.encrypt", data));
    }

    /**
     * encrypt with the algorithm and the key given, in place of the ones of your secret : {@code AES},
     * {@code RC4} or {@code TRIPLEDES}.
     */
    public String encryptWith(Object data, String algorithm) {
        return Read.text(run.call("system.encrypt", data, algorithm));
    }

    /**
     * encrypt with the algorithm and the key given, in place of the ones of your secret : {@code AES},
     * {@code RC4} or {@code TRIPLEDES}.
     */
    public String encryptWith(Object data, String algorithm, String pass) {
        return Read.text(run.call("system.encrypt", data, algorithm, pass));
    }

    /**
     * Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type
     * (an object for an object). {@code null} when the text does not decrypt with the key.
     */
    public Object decrypt(String data) {
        return run.call("system.decrypt", data);
    }

    /** decrypt with the algorithm and the key given, in place of the ones of your secret. */
    public Object decryptWith(String data, String algorithm) {
        return run.call("system.decrypt", data, algorithm);
    }

    /** decrypt with the algorithm and the key given, in place of the ones of your secret. */
    public Object decryptWith(String data, String algorithm, String pass) {
        return run.call("system.decrypt", data, algorithm, pass);
    }

    /**
     * Hashes any value (SHA256, with {@code common.nonce} of your secret, else {@code common.secret}) :
     * the same value always gives the same hex string, the one a field with {@code conversions: {
     * hashing: true }} stores. Compare hashes, not values.
     */
    public String hash(Object data) {
        return Read.text(run.call("system.hash", data));
    }

    /**
     * Reads your secret : {@code name} is a path with dots ('stripe.apiKey',
     * 'common.connectionString.mysql_8'), a path to an object gives the object, and an array of paths
     * gives an array of values. {@code fromSecretName} reads another secret of your account than the
     * default one. A name your default secret has no value for is read from the environment : the
     * variables the server lists in {@code am__secretsFromEnvironment}, and for a project moved from
     * Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
     */
    public Object getSecret(String name) {
        return run.call("system.getSecret", name);
    }

    /**
     * Reads your secret : {@code name} is a path with dots ('stripe.apiKey',
     * 'common.connectionString.mysql_8'), a path to an object gives the object, and an array of paths
     * gives an array of values. {@code fromSecretName} reads another secret of your account than the
     * default one. A name your default secret has no value for is read from the environment : the
     * variables the server lists in {@code am__secretsFromEnvironment}, and for a project moved from
     * Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
     */
    public Object getSecret(String name, String fromSecretName) {
        return run.call("system.getSecret", name, fromSecretName);
    }

    /** getSecret for several paths : their values, in the same order. */
    public List<Object> getSecrets(List<String> names) {
        return Read.values(run.call("system.getSecret", names));
    }

    /** getSecret for several paths : their values, in the same order. */
    public List<Object> getSecrets(List<String> names, String fromSecretName) {
        return Read.values(run.call("system.getSecret", names, fromSecretName));
    }

    /**
     * Calls an HTTP API from the server : {@code { url, method, headers, queryParams, body, timeout }}.
     * Returns its answer {@code { statusCode, ok, headers, body }}, the body parsed when it is JSON.
     * {@code bodyType} sends a form, files or bytes, {@code auth} says who asks, {@code responseType} and
     * {@code download} say how the answer is given, {@code followRedirects}, {@code retry}, {@code
     * throwOnError} and {@code allowFailure} what happens on the way.
     */
    public ExternalApiResponse callExternalApi(CallExternalApi data) {
        return ExternalApiResponse.of(run.call("system.callExternalApi", data));
    }

    /**
     * Several calls : a list runs them one after the other, {@code { type: 'parallel', data: [...] }} at
     * once, and groups nest. {@code id} names a call, {@code preProcess} and {@code postProcess} copy
     * values between calls. Gives a list of answers, nested like the calls.
     */
    public List<Object> callExternalApis(Object data) {
        return Read.values(run.call("system.callExternalApi", data));
    }

    /**
     * A token : of an API user ({@code { u, p }}, without name), of a person with the {@code name} of a
     * DB token generator ({@code { name, u, p }}), or a new one from a {@code refresh_token}. Returns
     * {@code { token, refresh_token, expires_in }}.
     */
    public TokenResponse getToken(GetToken data) {
        return TokenResponse.of(run.call("system.getToken", data));
    }

    /** Several tokens in one call : the answers in the same order. */
    public List<TokenResponse> getTokens(List<GetToken> data) {
        return Read.list(run.call("system.getToken", data), TokenResponse::of);
    }

    /**
     * Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB
     * ({@code { dbStats: 1 }}). Returns what the driver returns, the rows for a SELECT. {@code database}
     * : required on MongoDB and PostgreSQL.
     */
    public Object executeQuery(ExecuteQuery query) {
        return run.call("system.executeQuery", query);
    }

    /**
     * The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
     * documents. Handy in a migration which adds a column once.
     */
    public List<TableMetaField> getTableMeta(GetTableMeta data) {
        return Read.list(run.call("system.getTableMeta", data), TableMetaField::of);
    }

    /** getTableMeta for several tables : one list of columns per table, in the same order. */
    public List<List<TableMetaField>> getTableMetas(List<GetTableMeta> data) {
        return Read.list(run.call("system.getTableMeta", data), item -> Read.list(item, TableMetaField::of));
    }

    /**
     * Creates indexes on your tables and collections, on any of your databases, in one call. With
     * ifNotExists (the default) an index that is there already, by name or by the same fields, is
     * reported as EXISTS and left alone, so the call can run again and again : a migration script can
     * rely on it.
     */
    public List<IndexOperationResult> createIndexes(CreateIndexes data) {
        return Read.list(run.call("system.createIndexes", data), IndexOperationResult::of);
    }

    /**
     * Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as
     * an error.
     */
    public List<IndexOperationResult> dropIndexes(DropIndexes data) {
        return Read.list(run.call("system.dropIndexes", data), IndexOperationResult::of);
    }

    /** dropIndexes for several tables in one call. */
    public List<IndexOperationResult> dropIndexesOfMany(List<DropIndexes> data) {
        return Read.list(run.call("system.dropIndexes", data), IndexOperationResult::of);
    }

    /** The indexes of a table or collection : name, fields with their order, unique. */
    public List<IndexInfo> getIndexes(GetIndexes data) {
        return Read.list(run.call("system.getIndexes", data), IndexInfo::of);
    }

    /** The indexes of several tables : one list per table, in the same order. */
    public List<List<IndexInfo>> getIndexesOfMany(List<GetIndexes> data) {
        return Read.list(run.call("system.getIndexes", data), item -> Read.list(item, IndexInfo::of));
    }

    /**
     * Makes the changes the panel recorded into a migration script, in order, and is safe to run again
     * and again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it
     * made before and is missing (a table removed by hand) is made again (APPLIED), the rest runs once
     * per server. The first which fails throws. Any code can call it : a migration script, a custom API,
     * a scheduler, code sent from the API Testing page.
     */
    public List<RecordedChangeResult> applyRecordedChanges(ApplyRecordedChanges data) {
        return Read.list(run.call("system.applyRecordedChanges", data), RecordedChangeResult::of);
    }

    /**
     * Takes a lock shared by every run of your code, on every server and in every runner : one run at a
     * time does what it guards (or {@code maxHolders} runs). Give a name, or {@code { name, ttlSeconds,
     * waitSeconds, tries, retryDelayMs, maxHolders }}. While others hold it the answer is {@code
     * acquired: false} at once, unless the call waits for it. The lock frees itself after ttlSeconds (60
     * by default) : a run which crashes never blocks the others. Code only : no system API answers it
     * over HTTP.
     */
    public Lock getLock(GetLock data) {
        return Lock.of(run.call("system.getLock", data));
    }

    /**
     * Releases a lock getLock gave you : a run which waits for it gets it at once. {@code true} when your
     * code held it until now, {@code false} when its hold had ended (its ttlSeconds were over : others
     * may have held it meanwhile). Give the lock, or its token ; a lock which was not taken releases
     * nothing ({@code false}). Code only, as getLock.
     */
    public boolean releaseLock(String token) {
        return Read.flag(run.call("system.releaseLock", token));
    }

    /**
     * Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe,
     * GitHub, Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody
     * finds the right one by its time. {@code true} or {@code false}, never an error for a wrong
     * signature. Without {@code payload} the {@code signature} is compared with the secret itself : a
     * shared key. Code only : no system API answers it over HTTP.
     */
    public boolean verifySignature(VerifySignature data) {
        return Read.flag(run.call("system.verifySignature", data));
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     */
    public EmittedEvent emitEvent(String eventName) {
        return EmittedEvent.of(run.call("system.emitEvent", eventName));
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     */
    public EmittedEvent emitEvent(String eventName, Object eventData) {
        return EmittedEvent.of(run.call("system.emitEvent", eventName, eventData));
    }

    /**
     * Emits an event of your account : its listeners run with {@code eventData} (their {@code
     * g.req.eventData}), every one of them or only the ones named in {@code executeListeners}. Returns
     * the event with {@code outputArr}, what each listener returned.
     */
    public EmittedEvent emitEvent(String eventName, Object eventData, List<String> executeListeners) {
        return EmittedEvent.of(run.call("system.emitEvent", eventName, eventData, executeListeners));
    }

    /**
     * Sends {@code eventData} to the clients subscribed to this WebSocket event of your account. Returns
     * how many subscriptions it reached.
     */
    public long emitEventWS(String eventName) {
        return Read.whole(run.call("system.emitEventWS", eventName));
    }

    /**
     * Sends {@code eventData} to the clients subscribed to this WebSocket event of your account. Returns
     * how many subscriptions it reached.
     */
    public long emitEventWS(String eventName, Object eventData) {
        return Read.whole(run.call("system.emitEventWS", eventName, eventData));
    }

    /**
     * Runs the schema of a table on {@code data} without writing anything : the errors a save would give
     * ({@code sendingTo: 'UPDATE'} : an update by id, only the fields present are checked). {@code []}
     * when the data is fine ; an array of data gives one list per object.
     */
    public List<ResponseError> isValidDataForTable(IsValidDataForTable data) {
        return Read.list(run.call("system.isValidDataForTable", data), ResponseError::of);
    }

    /** Several checks : one list of errors per item, in the same order. */
    public List<List<ResponseError>> isValidDataForTables(List<IsValidDataForTable> data) {
        return Read.list(run.call("system.isValidDataForTable", data), item -> Read.list(item, ResponseError::of));
    }

    /**
     * Checks {@code data} against the body ({@code type: 'BODY'}) or query params ({@code
     * 'QUERY_PARAMS'}) schema of a custom API, without calling it. {@code []} when fine.
     */
    public List<ResponseError> isValidDataForCustomAPI(IsValidDataForCustomAPI data) {
        return Read.list(run.call("system.isValidDataForCustomAPI", data), ResponseError::of);
    }

    /** Several checks : one list of errors per item, in the same order. */
    public List<List<ResponseError>> isValidDataForCustomAPIs(List<IsValidDataForCustomAPI> data) {
        return Read.list(run.call("system.isValidDataForCustomAPI", data), item -> Read.list(item, ResponseError::of));
    }

    /**
     * Opens a connection with this connection string and closes it : {@code { success: true, data: true
     * }} when the database answers, else {@code { success: false, data: false, error }}. An array gives
     * an array.
     */
    public Checked isValidConnectionString(IsValidConnectionString data) {
        return Checked.of(run.call("system.isValidConnectionString", data));
    }

    /** isValidConnectionString for several connection strings : one answer per item, in the same order. */
    public List<Checked> isValidConnectionStrings(List<IsValidConnectionString> data) {
        return Read.list(run.call("system.isValidConnectionString", data), Checked::of);
    }
}
