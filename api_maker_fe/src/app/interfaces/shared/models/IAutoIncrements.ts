import { IModelBase } from './IModelBase';

export interface IAutoIncrements extends IModelBase {
    collection: string;
    database: string;
    field: string;
    id: number;
    instance: string;
    key: string;
    value: number;
}

export type IAutoIncrements_P = Partial<IAutoIncrements>;
export type IAutoIncrements_S = { [Property in keyof IAutoIncrements_P]: 1 | -1 };
