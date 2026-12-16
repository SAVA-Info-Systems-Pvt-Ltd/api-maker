import { ILog } from './ILog';

/**
 * Contract of the Log Explorer (`/utility/log-table/main`).
 *
 * The screen is a log search UI in the spirit of Kibana Discover : a time window, a free text box, a
 * facet sidebar and an event table. Everything it shows for one screenful comes from a single
 * `POST /logs/explorer/query` call, which is why the request carries `include` flags instead of the
 * client firing four parallel requests.
 *
 * Filtering is expressed as a list of `{ field, values, negate }` clauses rather than one named
 * property per column, so a new facet is a new enum member and nothing else. `ELogFilterField` is the
 * whitelist : a field name that is not in it never reaches the database.
 */

/** Fields a client is allowed to filter/facet on. Anything else is rejected. */
export enum ELogFilterField {
    category = 'category',
    requestMethod = 'requestMethod',
    statusCode = 'statusCode',
    statusClass = 'statusClass', // virtual : 2xx / 3xx / 4xx / 5xx, mapped onto a statusCode range.
    success = 'success',
    apiIdentity = 'apiIdentity',
    /** Name of the system API, whatever it was called for : every "Emit event" call, of any event. */
    systemApiName = 'systemApiName',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    server = 'server',
    apiUserName = 'apiUserName',
    apiAccessType = 'apiAccessType',
    isCachedResponse = 'isCachedResponse',
    hasConsoleLogs = 'hasConsoleLogs',
    errorCode = 'errorCode',
}

/** One filter clause. `negate` turns an "is one of" into an "is none of". */
export interface ILogFieldFilter {
    field: ELogFilterField;
    values: (string | number | boolean)[];
    negate?: boolean;
}

export interface ILogSearchFilter {
    /** ISO date. Both ends optional; the backend defaults to the last 24 hours. */
    from?: string;
    to?: string;

    /**
     * Free text. Matched (case insensitively) against the API identity, the URL, the API user and the
     * stored error message. This is a scan *inside* the window the indexes already narrowed to, so a
     * tight time range is what keeps it quick — facet filters below are the index-backed path.
     */
    text?: string;

    fields?: ILogFieldFilter[];

    /** Duration window, in milliseconds, on the recorded execution time. */
    minDurationMS?: number;
    maxDurationMS?: number;

    /** Live tail : return only events strictly newer than this position. */
    newerThan?: ILogSearchCursor;
}

/** Keyset position. Paging by `(createdAt, _id)` never repeats or skips a row the way `skip` does. */
export interface ILogSearchCursor {
    createdAt: string;
    _id: string;
}

export type TLogSort = 'newest' | 'oldest' | 'slowest' | 'fastest';

export interface ILogQueryRequest {
    filter?: ILogSearchFilter;
    sort?: TLogSort;
    /** Page size for `rows`. Clamped by the backend. */
    limit?: number;
    cursor?: ILogSearchCursor;
    /** Which blocks to compute. Paging asks for rows only; a filter change asks for everything. */
    include?: {
        rows?: boolean;
        histogram?: boolean;
        facets?: boolean;
        summary?: boolean;
    };
    /** Facet fields to compute. Defaults to the sidebar set. */
    facetFields?: ELogFilterField[];
    /** Target number of histogram buckets. Clamped by the backend. */
    buckets?: number;
}

export interface ILogHistogramBucket {
    /** Bucket start, epoch millis. */
    t: number;
    total: number;
    success: number;
    fail: number;
}

export interface ILogHistogram {
    buckets: ILogHistogramBucket[];
    bucketMS: number;
    from: number;
    to: number;
}

export interface ILogFacetValue {
    value: string | number | boolean;
    count: number;
}

export interface ILogFacet {
    field: ELogFilterField;
    values: ILogFacetValue[];
    /**
     * True when the counts come from the most recent `sampleSize` matching events rather than the whole
     * match — the cap that keeps the sidebar cheap on a collection with millions of documents.
     */
    sampled: boolean;
}

export interface ILogSummary {
    /** Exact, up to the counting cap. */
    total: number;
    /** True when `total` hit the counting cap, so it reads as "at least this many". */
    totalCapped: boolean;
    /** Exact (same cap) — counted straight off the `(user, success, createdAt)` index. */
    successCount: number;
    failCount: number;
    errorRate: number;

    // The averages below come from the most recent `sampleSize` matching events rather than from all of
    // them : they need fields no index carries, so an exact answer would mean reading every matching
    // document. `sampled` says which kind of answer this is, and the UI says so too.
    avgDurationMS: number;
    maxDurationMS: number;
    /** Calls slower than `slowThresholdMS`. */
    slowCount: number;
    slowThresholdMS: number;
    bytesIn: number;
    bytesOut: number;
    rowCount: number;
    cacheHitCount: number;
    sampled: boolean;
    sampleSize: number;
}

export interface ILogQueryResponse {
    rows?: ILog[];
    nextCursor?: ILogSearchCursor;
    hasMore?: boolean;
    histogram?: ILogHistogram;
    facets?: ILogFacet[];
    summary?: ILogSummary;
    /** Server side time spent, milliseconds — shown in the UI footer like a search engine does. */
    tookMS: number;
    /** Window actually used after defaults/clamping, epoch millis. */
    from: number;
    to: number;
    /** Facet sample size in force for this answer. */
    facetSampleSize?: number;
}

export interface ILogExportRequest {
    filter?: ILogSearchFilter;
    sort?: TLogSort;
    limit?: number;
    format?: 'csv' | 'json';
}
