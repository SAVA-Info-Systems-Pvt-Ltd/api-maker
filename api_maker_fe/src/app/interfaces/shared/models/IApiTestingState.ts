import { ISupportedAPIParam } from '../../../../assets/schema-types/types';
import { EApiTestingStateKind, EApiTestingStateScope } from '../../../enums/shared/EApiTestingState';
import { IModelBase } from './IModelBase';

/**
 * What came back from the last run of the request.
 *
 * The auto recorder only keeps an excerpt (the first and the last lines of the body) so a page which is used all
 * day does not fill the database with response bodies, while a state the user saved on purpose keeps everything:
 * "head" then holds the whole body and "truncated" is false.
 */
export interface IApiTestingStateResponse {
    status?: number;
    statusText?: string;
    contentType?: string;
    /** Already formatted by the page, e.g. "824ms" / "1.2s". */
    duration?: string;
    sizeBytes?: number;

    totalLines?: number;
    omittedLines?: number;
    truncated?: boolean;

    /** Whole body when not truncated, otherwise the first lines of it. */
    head?: string;
    /** Only filled when truncated. */
    tail?: string;
}

/**
 * One recorded state of the API Testing page: everything needed to send the same request again.
 *
 * The identity of what was being tested is stored as plain names ("instanceName", "apiName", ...) rather than as
 * references, because a state outlives the row it points at — the API can be renamed, deleted, or pulled from a
 * branch which does not have it. Applying a state therefore matches on those names and simply skips whatever is
 * no longer there instead of failing.
 */
export interface IApiTestingState extends IModelBase {
    name: string;
    kind: EApiTestingStateKind;
    scope: EApiTestingStateScope;

    /** Shown first in the list and never trimmed away by the auto recorder. */
    isFavorite?: boolean;
    description?: string;
    /** Name of the user who saved it, so a shared state says who it came from. */
    savedByName?: string;

    // ==== which item of which category the state belongs to ====

    /** EAPICategory of the tab the state was taken from. */
    apiCategory: string;
    /**
     * Stable key of the tested item inside its category, used to list "the states of this API".
     * Built by "getApiTestingTargetKey" so that both sides always agree on it.
     */
    targetKey: string;

    apiGuid?: string;
    /** "id" of ISupportedAPI (EAPIId or a composite id), not the mongo _id. */
    apiIdentifier?: string;
    apiName?: string;
    apiUrl?: string;
    requestMethod?: string;

    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    eventName?: string;
    eventListenerName?: string;

    /** The tab was testing a hook rather than the API itself. */
    testHook?: boolean;
    /** 'pre' | 'post' for the instance / database / collection hook categories. */
    insDbColHookType?: string;
    selectedVersionName?: string;
    selectedHookName?: string;

    // ==== the request itself ====

    headers?: ISupportedAPIParam[];
    params?: ISupportedAPIParam[];
    queryParams?: ISupportedAPIParam[];
    reqBodyFormData?: ISupportedAPIParam[];
    reqBody?: string;
    /** EApiRequestBodyType */
    requestBodyType?: string;
    /** Contents of the code editor when the request was sent. */
    code?: string;

    // ==== what came back ====

    response?: IApiTestingStateResponse;
}

export type IApiTestingState_P = Partial<IApiTestingState>;
export type IApiTestingState_S = { [Property in keyof IApiTestingState_P]: 1 | -1 };
