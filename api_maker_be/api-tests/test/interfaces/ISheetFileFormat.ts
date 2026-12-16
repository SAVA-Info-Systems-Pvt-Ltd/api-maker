/**
 * Shape of each generated test data file in test/data/ts/sheets/*.ts
 * The loader (getAllTabDataTs) maps this back to ISheetFormat at runtime.
 *
 * Types are intentionally looser than ISheetSettings / ISheetTestRow because:
 *  - ins can be a single string or an array of strings (or '*')
 *  - method is lowercase in the source data ('get', 'post', ...)
 *  - StatusCode / ErrorsCount / DataCount are numbers in the source data
 *    (the runtime coerces them via parseInt before assertions)
 */
export interface ISheetFileFormat {
    name: string;
    settings: ISheetFileSettings;
    tabs: ISheetFileTab[];
}

export interface ISheetFileSettings {
    ins?: string | string[];
    db?: string;
    col?: string;
    method?: string;
    run?: { [tabName: string]: string[] };
}

export interface ISheetFileTab {
    id: string;
    tabSettings: ISheetFileSettings;
    tests: ISheetFileTestRow[];
}

export interface ISheetFileTestRow {
    /** The number of the row among all the sheets : it names the row in reports and notes. mocha does not read it. */
    No?: number;
    Id?: string;
    TestName?: string;
    Collection?: string;
    Method?: string;
    Params?: string;
    QueryParams?: any; // object literal when JSON-parseable, string for raw query strings
    QueryParamsStr?: string;
    Body?: any; // object literal when JSON-parseable, template literal for require() expressions
    Code?: string;
    Headers?: any; // object literal when JSON-parseable
    StatusCode?: string | number;
    Url?: string;
    Success?: any;
    ErrorsCount?: string | number;
    DataCount?: string | number;
    PreHook?: string;
    Validate?: string;
    ValidateEachItem?: string;
    PostHook?: string;
    RetryTillMillis?: number; // see ISheetTestRow.RetryTillMillis
    // The token of a person of the admin panel this row asks as, in the place of the token of the process : a pre hook sets it.
    AuthorizationOfRow?: string;
    OutsideThePanel?: boolean; // see ISheetTestRow.OutsideThePanel
    Doc?: string;
    Docs?: string;
}
