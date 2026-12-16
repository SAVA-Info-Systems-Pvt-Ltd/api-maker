import { IDataValidation, IResponseError, ISchemaType } from '../../../../assets/schema-types/types';
import { IKTreeBaseItem } from '../plugins/k/IKTreeBaseItem';
import { IInstance } from './IInstance';
import { IModelBase } from './IModelBase';

export interface ISchema extends IModelBase {
    // instance: string; // _id of IInstance;
    // instanceOriginal: string; // _id of IInstance // Admin user instance
    name?: string; // Folder name in git. Falls back to guid when absent.
    instanceName: string;
    databaseName: string;
    collectionName: string;
    properties: ISchemaType;
    validations: IDataValidation[];
    propertiesCode: string;
    user: string; // _id of IUser

    // manually calculated db fields.
    calculated?: ISchemaCalculatedProperties;

    // manually added field
    propertyItems: IKTreeBaseItem[];
    schema?: any; // it will be return from code.
    overrides?: ISchemaOverride[];

    tableCreateTime: string;
    tableUpdateTime: string;

    // calculated properties not saved in db.
    instanceFull?: IInstance;
    propertiesCodeJS: string;
    propertiesCodeMap: string;
    warnings?: IResponseError[]; // we might get them while saving them

    // Below are used in ER diagram tree
    idTree?: string;
    value?: {
        _id: string;
    };
}

export type ISchema_P = Partial<ISchema>;
export type ISchema_S = { [Property in keyof ISchema_P]: 1 | -1 };

export interface ISchemaCalculatedProperties {
    primaryKey?: string;
    concurrencyControlField?: string;
    hasSuperKey?: boolean;
}

export interface ISchemaOverride {
    path: string,
    value: any;
}
