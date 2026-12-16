import * as undici from "undici";
import { ITestApiResFormat } from "./ITestApiResFormat";
import { ITestGlobals } from "./ITestGlobals";

export interface ISheetFormat {
  id: string;
  path: string;
  name: string;
  tabs: ISheetTab[]; // 'COMMON!A1:Z10000'
}

export interface ISheetTab {
  id: string;
  range?: string;
  dataRows: ISheetTestRow[];
  tabSettings: ISheetSettings;
}

export interface ISheetSettings {
  ins: string;
  db: string;
  col: string;
  method: undici.Dispatcher.HttpMethod;
  run: {
    // map of tab name and array of ids
    [tabName: string]: string[];
  };
}

export interface ISheetTestRow {
  /** The number of the row among all the sheets : it names the row in reports and notes. mocha does not read it. */
  No?: number;
  Id: string | number; // We are writing in string, but excel read driver can convert it to number.
  TestName: string;
  Collection: string;
  Method: string;
  Params: string;
  QueryParams: string;
  QueryParamsStr: string; // if this value present then do not consider QueryParams.
  Body: string;
  Code: string;
  Headers: any; // excel will give string, we will convert to object.
  StatusCode: string;
  Url: string;
  Success: any;
  ErrorsCount: string;
  DataCount: string;
  PreHook: string;
  Validate: string;
  ValidateEachItem: string; // this validation will run for every item of data.
  PostHook: string;
  // Only for things nothing can signal the end of, like a cron scheduler doing its next run. The call and its
  // validations are repeated until they pass or this many milliseconds have gone by, so it costs only what it needs.
  RetryTillMillis?: number;
  // The token of a person of the admin panel this row asks as, in the place of the token of the process : a pre hook sets it.
  AuthorizationOfRow?: string;
  // A row which asks for x-am-meta is sent as the page of API testing of the admin panel sends it (inside its encrypted
  // channel) : true sends it over plain HTTP, as any other caller does.
  OutsideThePanel?: boolean;

  // settings tab fields
  Settings: string;
  Notes: string;
  SettingsBackup: string;

  // calculated properties for error printing purpose
  finalUrl?: string;
  finalQuery?: any;
  finalBody?: any;
  testGlobals?: ITestGlobals;
  resp?: ITestApiResFormat<any>;
  startTime?: number;
}
