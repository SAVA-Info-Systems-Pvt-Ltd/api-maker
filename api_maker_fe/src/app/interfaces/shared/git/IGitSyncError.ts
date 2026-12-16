import { IResponseError } from '../../../../assets/schema-types/types';

export interface IGitSyncError {
    name: string;
    errors: IResponseError[];
}
