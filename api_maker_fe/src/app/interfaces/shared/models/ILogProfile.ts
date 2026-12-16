import { IGroupModelApisRegex, IGroupModelQueryParams, IGroupModelQueryParamsMap } from './IGroup';
import { IModelBase } from './IModelBase';

export interface ILogProfile extends IModelBase {
    name: string;
    isDefault: boolean;
    apisRegex: IGroupModelApisRegex;
    queryParams: IGroupModelQueryParams; // it should be same as group's queryParams
    user: string; // _id of IUser
    supportedApiLog: {
        // "mongodb:addin_db:add_to_set_example:GEN_GET_ALL" : { saveResponseInLog: true }
        [ins_db_col_apiName: string]: ILogApiLevelSettings;
    };
    functionsLog: { [_id: string]: ILogApiLevelSettings; };
    systemApisLog: { [_id: string]: ILogApiLevelSettings; };
    eventLog: { [_id: string]: ILogApiLevelSettings; };
    schedulersLog: { [_id: string]: ILogApiLevelSettings; };
    webSocketEventsLog: { [_id: string]: ILogApiLevelSettings; };

    // calculated properties
    queryParamsMap: IGroupModelQueryParamsMap;
}

export type ILogProfile_P = Partial<ILogProfile>;
export type ILogProfile_S = { [Property in keyof ILogProfile_P]: 1 | -1 };

export interface ILogApiLevelSettings {
    saveResponseInLog: boolean;
}
