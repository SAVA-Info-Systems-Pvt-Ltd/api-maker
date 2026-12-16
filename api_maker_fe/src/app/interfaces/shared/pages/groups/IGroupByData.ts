import { IIDCObject } from '../../IIDCObject';
import { IPrimeNGTreeBaseItem } from '../../plugins/primeng/IPrimeNGTreeBaseItem';

export interface IGroupByData extends IIDCObject {
    name: string; // need to set this field.

    // manually added fields
    _id?: string;
    isGroup?: boolean;
    level1: boolean;
    level2: boolean;
    saveResponseInLog: boolean;

    // k properties
    aggregates?: any;
    field?: string;
    value?: any;
    category: string;

    // PrimeNG tree fields.
    children: IPrimeNGTreeBaseItem[]; // ISupportedAPI[] | IGroupByData[];
    parent: any; // automatically added by PrimeNG
    expanded?: boolean; // automatically added by PrimeNG
    partialSelected?: boolean; // automatically added by PrimeNG
}
