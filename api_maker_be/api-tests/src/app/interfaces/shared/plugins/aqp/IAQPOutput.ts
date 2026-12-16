import { IDeepFormat } from '../../../../../assets/schema-types/types';

export interface IAQPOutput {
    find?: any;
    skip?: number;
    limit?: number;
    sort?: any;
    select?: any;
    deep?: IDeepFormat[] | string[] | string;
    groupBy?: string;
    getTotalCount?: boolean;

    // calculated property
    'deep[]'?: IDeepFormat; // axios converts array into this type of property.
}
