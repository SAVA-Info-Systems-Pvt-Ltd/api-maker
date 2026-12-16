import { IAQPOutput } from './shared/plugins/aqp/IAQPOutput';
import { IApiHook } from './shared/models/IApiVersion';
import { IApiUser } from './shared/models/IApiUser';
import { EContentType, EStatusCode, IBaseParams, ICodeRunByResponse, IExecutedEvents, IRequestInfo, IResponseError, ISandboxReqAuthObj, ISeparateSandboxSettings } from '../../assets/schema-types/types';
import { IAmTestCase } from './shared/models/IAmTestCase';
import { EAPICategory } from '../enums/shared/EAPICategory';
import { ISandboxCoverage } from './shared/test-run/ITestRun';

export interface ISandboxRequestCoverage {
    /** The run, one profiler session in every process the run touches. */
    sessionId: string;
    /** The run is over after this request. */
    end?: boolean;
}

export interface ISandboxRequest {
    requestId?: string; // unique request id for every request.
    headers?: any;
    params?: IBaseParams;
    query?: IAQPOutput;
    body?: any;
    eventData?: any;
    preHookGlobal?: any;
    postHookGlobal?: any;
    reqInfo?: IRequestInfo;

    // test case related fields
    testCase?: IAmTestCase; // it will have value, when request is coming from test case.
    /** Test cases : only list the names of the small tests of the file, run none of them. */
    testCaseListOnly?: boolean;
    /**
     * Set on every request of an admin while one of its test runs collects coverage (TestCoverageUtils) : the sandbox
     * keeps V8 counting and answers with what ran, in `res.coverage`. `end` on the last request of a run.
     */
    coverage?: ISandboxRequestCoverage;

    // dynamically added fields.
    postHooks?: IApiHook[];
    executedEvents?: IExecutedEvents;

    // fields required for saving log.
    // host?: string; // must be ip:port, used in SysGlobal.
    protocol?: string;
    originalUrl?: string;
    remoteAddress?: string;
    auth?: ISandboxReqAuthObj;
    schedulerName?: string;
    schedulerLabel?: string;

    // Used in pre hook, if we return something from hook, it will be returned to user.
    stopExecutionOnReturn?: boolean; // if true then it will not execute next hook when user returns something from it.

    /** It will be true, when request is coming from actual end user and not from internal code like custom API or not from AM UI. */
    isApiRequestFromUser?: boolean;

    /** The calling API user — set by hook execution to filter hooks by groupNames. */
    apiUser?: IApiUser;

    /**
     * Milliseconds this request spent **getting hold of** a sandbox, as opposed to running code in one.
     *
     * That is the pool `acquire` : queueing behind other requests for a free container, and — on a cold
     * start — creating the container and running the process initializers. None of it is work the API
     * itself did, so both `am_logs.executionTimeMS` and the Analytics latency subtract it (see
     * `SandboxUtils.addSandboxSpinupMS`). Accumulated, because one request can acquire more than once
     * (pre-hooks, the API code and post-hooks are separate `runCode` groups).
     *
     * Left `undefined` when no sandbox was involved at all, which is the common case for a plain
     * instance API with no hooks.
     */
    sandboxSpinupMS?: number;
}

export interface ISandboxResponse {
    statusCode?: EStatusCode;
    contentType?: EContentType;
    output?: any;
    totalCount?: number;
    shared?: any; // shared object for user to use.
    headers?: any;
    errors?: IResponseError[];
    warnings?: IResponseError[];
    logs?: string[];
    /** What ran in the process for a covered request, see SCoverageUtils. Taken out by SandboxUtils.runCode, never reaches an API response. */
    coverage?: ISandboxCoverage;

    // code run related fields
    runBy?: ICodeRunByResponse[];
    isReturnByUser?: boolean; // true means user did return from code with some value.
    returnEvenIfOutputIsGenerated?: boolean; // true means execution should be stopped because user did return from hooks.
}

export interface ISandboxOutput {
    req: ISandboxRequest;
    res: ISandboxResponse;
}

export interface ICodeToRun {
    apiCategory?: EAPICategory; // It is actual API category selected in UI
    code?: string;
    codeSourceMap?: string;
    /**
     * It will not present for isTestingHookRequest true and test case type request which performance is not that much important.
     * If present, EvalUtils will cache compiled function.
     */
    codeHash?: string;
    codeType?: ECodeRunType;
    codeName?: string;
    /**
     * Name of the script the code runs as : in its stack traces, and in the url of its coverage. "MainSandbox.ts" when
     * absent. A custom API run inside a test case (g.sys.test.runCustomApi) is named after itself, so the frames of
     * the API and the frames of the test are each mapped with their own source map.
     */
    sourceFile?: string;
    isBeforeGitPull?: boolean; // it will be true if it is coming from before git pull process.
    runOnNativeProcess?: boolean;
    doNotReturnOnOutput?: boolean; // It will be true for custom api code and it will not return even if it has output.

    /** Code will be executed on separate sandbox. */
    separateSandboxSettings?: ISeparateSandboxSettings;
}

export enum ECodeRunType {
    pre_hook = 'pre_hook',
    post_hook = 'post_hook',
}
