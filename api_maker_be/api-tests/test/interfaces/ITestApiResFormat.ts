import { IAPIResponse } from '../../src/assets/schema-types/types';

export interface ITestApiResFormat<T> extends IAPIResponse<T> {
    httpStatus: number;
    headers: any;
    requestHeaders: any;
}
