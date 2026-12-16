import { EAPIAccessType, EStatusCode, IAPIResponseMeta, IResponseError } from '../../../../assets/schema-types/types';
import { EAPICategory } from '../../../enums/shared/EAPICategory';

export interface ILog {
    _id?: string;
    url?: string;
    requestMethod?: string;
    success: boolean;
    statusCode: EStatusCode;

    server: string;
    category: EAPICategory;

    instanceName?: string; // Plain instance name
    // instanceLabel?: string;
    databaseName?: string;
    collectionName?: string;
    instanceApiName?: string;
    instanceApiLabel?: string;

    customApiName?: string;
    // customApiLabel?: string;

    systemApiName?: string;


    apiUserName?: string;
    apiAccessType?: EAPIAccessType;

    reqPayload?: string;
    reqHeaders?: any;
    queryParams?: string;
    pathVariables?: string;
    meta?: IAPIResponseMeta;

    resHeaders?: any;
    resPayload?: any; // ignore it because it can be heavy.
    rowCount?: number; // consider it only for instance APIs.

    apiErrors?: IResponseError[];
    warnings?: IResponseError[];
    logs?: string;
    stackTraceErrors?: any[];

    user: string; // _id of IUser
    createdAt?: Date;
    updatedAt?: Date;

    schedulerName?: string;
    // schedulerLabel?: string;

    // webSocketIds?: string;
    webSocketEventName?: string;

    // eventId?: string;
    eventName?: string;

    isCachedResponse?: boolean; // todo: it should have value that response was cached or not.

    // ── Fields below are denormalised at write time for the Log Explorer ──
    // They exist so the screen can filter, facet and sort without opening the heavy parts of the
    // document (payloads, headers, console log text) and without the client having to reassemble a
    // name out of seven optional columns on every row.

    /**
     * Stable, compact identity of the API this call hit — `instance:db:collection:apiId`, a custom API
     * name, `event:<name>`, …
     */
    apiIdentity?: string;

    /** Correlation id of the originating request — ties nested/sandbox calls of one request together. */
    requestId?: string;

    /**
     * Execution time in milliseconds, as a number, so it can be filtered and sorted on.
     *
     * **Excludes sandbox spin-up** — the time the request spent queueing for a free sandbox container
     * and, on a cold start, creating one. That is infrastructure cost, not the API's, and leaving it in
     * made the first call to any API look pathologically slow. What was removed is kept in
     * `sandboxSpinupMS` so nothing is hidden.
     */
    executionTimeMS?: number;

    /**
     * Sandbox acquire time removed from `executionTimeMS`, in milliseconds.
     *
     * Absent when no sandbox was involved (a plain instance API with no hooks) or when the container
     * was already warm and free, which is the overwhelmingly common case.
     */
    sandboxSpinupMS?: number;

    /** Payload sizes in bytes, recorded even when the payload itself is not stored. */
    reqSize?: number;
    resSize?: number;

    /** First API error, flattened, so a failure is readable straight from the table. */
    errorMessage?: string;
    errorCode?: string;

    /** Whether the call produced console output — lets the explorer offer a "has logs" filter. */
    hasConsoleLogs?: boolean;

    clientIp?: string;
    userAgent?: string;

    logNameForUI?: string;
    isNewInGrid?: boolean;
    $or?: any[]; // used in making filter query for log table.
    $and?: any[]; // used in making filter query for log table.
}

export type ILog_P = Partial<ILog>;
export type ILog_S = { [Property in keyof ILog_P]: 1 | -1 };
