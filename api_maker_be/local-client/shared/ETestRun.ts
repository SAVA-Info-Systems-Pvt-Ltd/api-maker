/**
 * A run of test cases : started from the Test Cases page, from the local client (`npm run test`) or from the
 * `/run` route, it always goes through TestCaseRunUtils and reports itself with these values.
 */
export enum ETestRunEventType {
    /** The run knows what it is going to execute : every test case with the names of its small tests. */
    PLAN = 'PLAN',
    /** One test case file is being executed. */
    TEST_CASE_STARTED = 'TEST_CASE_STARTED',
    /** One test case file finished, with the result of each of its small tests. */
    TEST_CASE_FINISHED = 'TEST_CASE_FINISHED',
    /** The run is over : summary and, when it was asked for, the code coverage. */
    FINISHED = 'FINISHED',
}

export enum ETestRunStatus {
    RUNNING = 'RUNNING',
    PASSED = 'PASSED',
    FAILED = 'FAILED',
    CANCELLED = 'CANCELLED',
    /** The run itself broke (no sandbox, no such user ...), not a test. */
    ERROR = 'ERROR',
}

/** What a covered file is, so the report and the IDE gutters can be read by kind. */
export enum ECoverageFileKind {
    CUSTOM_API = 'CUSTOM_API',
    UTILITY_CLASS = 'UTILITY_CLASS',
    TEST_CASE = 'TEST_CASE',
}

/** Where a run was started from. */
export enum ETestRunSource {
    BROWSER = 'BROWSER',
    LOCAL_CLIENT = 'LOCAL_CLIENT',
    API = 'API',
}
