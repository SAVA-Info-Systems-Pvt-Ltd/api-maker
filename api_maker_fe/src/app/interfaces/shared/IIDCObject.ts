import { IDeepFormat, ISchemaProperty } from '../../../assets/schema-types/types';

export interface IIDCObject {
    instanceName: string;
    databaseName: string;
    collectionName: string;
    column: string;

    indexNames?: string[];
}

export interface IDeepFormatInternal extends IDeepFormat {
    propertiesObj?: ISchemaProperty;
    lastSuccessfulPath?: string;
}
